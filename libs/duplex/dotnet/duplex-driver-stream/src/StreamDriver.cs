#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Threading;
using Typeport.Typecast.Binary.Envelope;

namespace Typeport.Duplex.Driver.Stream;

public sealed class StreamDriver : IQueuingDriver, IDisposable
{
    /// <summary>Up to this size, copying a batch costs less than a separate write for its header.</summary>
    private const int MaxJoinedBatchBytes = 16 * 1024;

    /// <summary>
    /// Minimum free send buffer of a socket that polls as writable: the default low-water mark on
    /// macOS, the lowest of the supported platforms.
    /// </summary>
    private const int MinWritableBytes = 2048;
    private const int CloseLimitMilliseconds = 5000;

    private readonly System.IO.Stream stream;
    private readonly Hub hub;
    private readonly Socket? socket;
    private readonly object syncRoot = new object();
    private readonly Queue<byte[]> batchQueue = new Queue<byte[]>();
    private byte[] record = Array.Empty<byte>();
    private long queuedBytes;
    private bool isClosing;
    private Thread? writer;
    private Timer? closeTimer;
    private Thread? reader;
    private int active = 1;

    public StreamDriver(
        Hub hub,
        System.IO.Stream stream,
        string name,
        ITransportSecurity? security = null
    )
        : this(hub, stream, name, security, null) { }

    private StreamDriver(
        Hub hub,
        System.IO.Stream stream,
        string name,
        ITransportSecurity? security,
        Socket? socket
    )
    {
        this.socket = socket;
        this.hub = hub;
        this.stream = stream;
        Name = name;
        Transport = new Transport(hub, this, security);
    }

    public string Name { get; }

    public Transport Transport { get; }

    public long QueuedBytes => Interlocked.Read(ref queuedBytes);

    public static StreamDriver CreateFromTcpClient(
        Hub hub,
        TcpClient client,
        ITransportSecurity? security = null
    )
    {
        client.NoDelay = true;
        return new StreamDriver(hub, client.GetStream(), "tcp", security, client.Client);
    }

    public void Start()
    {
        reader = new Thread(Read) { IsBackground = true, Name = $"duplex {Name} reader" };
        reader.Start();
    }

    /// <summary>Never blocks on a peer that stops reading. Queued batches count toward the transport's limit.</summary>
    public void Send(byte[] batch)
    {
        lock (syncRoot)
        {
            if (Volatile.Read(ref active) == 0)
            {
                return;
            }
            if (TryWriteDirectly(batch))
            {
                return;
            }
            Interlocked.Add(ref queuedBytes, batch.Length);
            batchQueue.Enqueue(batch);
            if (writer == null)
            {
                writer = new Thread(Write) { IsBackground = true, Name = $"duplex {Name} writer" };
                writer.Start();
            }
            else
            {
                Monitor.Pulse(syncRoot);
            }
        }
    }

    /// <summary>Waking the writer thread costs more than a small write. The caller must own the lock.</summary>
    private bool TryWriteDirectly(byte[] batch)
    {
        // The count includes the batch being written, so at zero the writer thread is idle.
        if (
            socket == null
            || QueuedBytes > 0
            || batch.Length + LengthEnvelope.Instance.CreateHeader(batch.Length).Length
                > MinWritableBytes
        )
        {
            return false;
        }
        try
        {
            if (!socket.Poll(0, SelectMode.SelectWrite))
            {
                return false;
            }
            WriteRecord(batch);
        }
        catch (Exception error)
            when (error is IOException
                || error is SocketException
                || error is ObjectDisposedException
            )
        {
            End();
        }
        return true;
    }

    public byte[] GetRandomBytes()
    {
        var bytes = new byte[16];
        using (var generator = RandomNumberGenerator.Create())
        {
            generator.GetBytes(bytes);
        }
        return bytes;
    }

    /// <summary>
    /// Writes synchronously, because an asynchronous write makes the socket non-blocking and a
    /// synchronous read on another thread can then fail with a spurious timeout.
    /// </summary>
    private void Write()
    {
        try
        {
            for (var batch = DequeueBatch(); batch != null; batch = DequeueBatch())
            {
                WriteRecord(batch);
                Interlocked.Add(ref queuedBytes, -batch.Length);
            }
        }
        catch (Exception error) when (error is IOException || error is ObjectDisposedException)
        {
            lock (syncRoot)
            {
                batchQueue.Clear();
                Interlocked.Exchange(ref queuedBytes, 0);
            }
        }
        End();
    }

    /// <summary>Blocks until a batch is queued. Returns null once the driver is closing and the queue is empty.</summary>
    private byte[]? DequeueBatch()
    {
        lock (syncRoot)
        {
            if (batchQueue.Count > 0)
            {
                return batchQueue.Dequeue();
            }
        }
        stream.Flush();
        lock (syncRoot)
        {
            while (batchQueue.Count == 0)
            {
                if (isClosing)
                {
                    return null;
                }
                Monitor.Wait(syncRoot);
            }
            return batchQueue.Dequeue();
        }
    }

    private void WriteRecord(byte[] batch)
    {
        var header = LengthEnvelope.Instance.CreateHeader(batch.Length);
        if (batch.Length > MaxJoinedBatchBytes)
        {
            stream.Write(header, 0, header.Length);
            stream.Write(batch, 0, batch.Length);
            return;
        }
        var length = header.Length + batch.Length;
        if (record.Length < length)
        {
            record = new byte[Math.Max(length, record.Length * 2)];
        }
        Buffer.BlockCopy(header, 0, record, 0, header.Length);
        Buffer.BlockCopy(batch, 0, record, header.Length, batch.Length);
        stream.Write(record, 0, length);
    }

    private void Read()
    {
        var records = new Typecast.Stream.Read.RecordStream(LengthEnvelope.Instance);
        var bytes = new byte[64 * 1024];
        try
        {
            for (; ; )
            {
                var count = stream.Read(bytes, 0, bytes.Length);
                if (count == 0)
                {
                    break;
                }
                records.Process(bytes, count, batch => hub.Post(() => Transport.Receive(batch)));
            }
        }
        catch (Exception error)
            when (error is IOException
                || error is ObjectDisposedException
                || error is Typecast.Core.Envelope.StreamException
            ) { }
        End();
    }

    private void End()
    {
        Disconnect();
        CloseStream();
    }

    private void Disconnect()
    {
        if (Interlocked.Exchange(ref active, 0) == 1)
        {
            hub.Post(Transport.Disconnect);
        }
        lock (syncRoot)
        {
            isClosing = true;
            Monitor.Pulse(syncRoot);
        }
    }

    private void CloseStream()
    {
        lock (syncRoot)
        {
            closeTimer?.Dispose();
            closeTimer = null;
        }
        try
        {
            stream.Dispose();
        }
        catch (IOException) { }
    }

    /// <summary>Closes the stream after writing the queued batches, or after 5 seconds.</summary>
    public void Dispose()
    {
        lock (syncRoot)
        {
            if (isClosing)
            {
                return;
            }
            Disconnect();
            if (writer != null)
            {
                closeTimer = new Timer(
                    _ => CloseStream(),
                    null,
                    CloseLimitMilliseconds,
                    Timeout.Infinite
                );
                return;
            }
        }
        CloseStream();
    }
}
