#nullable enable
using System;
using System.IO;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Threading;

namespace Typeport.Duplex.Driver.Stream;

public sealed class StreamDriver : IDriver, IDisposable
{
    private readonly System.IO.Stream stream;
    private readonly Hub hub;
    private Thread? reader;
    private int active = 1;

    public StreamDriver(Hub hub, System.IO.Stream stream, string name)
    {
        this.hub = hub;
        this.stream = stream;
        Name = name;
        Transport = new Transport(hub, this);
    }

    public string Name { get; }

    public Transport Transport { get; }

    public static StreamDriver CreateFromTcpClient(Hub hub, TcpClient client)
    {
        client.NoDelay = true;
        return new StreamDriver(hub, client.GetStream(), "tcp");
    }

    public void Start()
    {
        reader = new Thread(Read) { IsBackground = true, Name = $"duplex {Name} reader" };
        reader.Start();
    }

    public void Send(byte[] batch)
    {
        if (Volatile.Read(ref active) == 0)
        {
            return;
        }
        try
        {
            var header = Typecast.Binary.Envelope.LengthEnvelope.Instance.CreateHeader(
                batch.Length
            );
            stream.Write(header, 0, header.Length);
            stream.Write(batch, 0, batch.Length);
            stream.Flush();
        }
        catch (Exception error) when (error is IOException || error is ObjectDisposedException)
        {
            End();
        }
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

    private void Read()
    {
        var batches = new Typecast.Stream.Read.RecordStream(
            Typecast.Binary.Envelope.LengthEnvelope.Instance
        );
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
                batches.Process(bytes, count, batch => hub.Post(() => Transport.Receive(batch)));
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
        if (Interlocked.Exchange(ref active, 0) == 0)
        {
            return;
        }
        hub.Post(Transport.Disconnect);
        try
        {
            stream.Dispose();
        }
        catch (IOException) { }
    }

    public void Dispose() => End();
}
