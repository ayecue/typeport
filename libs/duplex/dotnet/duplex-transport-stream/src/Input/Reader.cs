#nullable enable
using System;
using System.Buffers;
using System.Net.Sockets;
using System.Threading;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Reads records inline on a shared <see cref="SocketSelector"/> for TCP sockets (avoiding both per-connection OS
/// threads and ThreadPool dispatch overhead) or on a dedicated thread for blocking streams, and posts them to the hub
/// in order within the limits of its gate.
/// </summary>
internal sealed class BatchReader
{
    private const int ReadBytes = 64 * 1024;
    private const int InboxCapacity = 16;
    private const int InboxMask = InboxCapacity - 1;

    private readonly System.IO.Stream stream;
    private readonly Socket? socket;
    private readonly Action<FailureCategory?, bool> end;
    private readonly InputGate gate = new();
    private readonly byte[]?[] inbox = new byte[]?[InboxCapacity];
    private readonly Action receiveNext;
    private int inboxHead;
    private int inboxTail;
    private RecordStream? socketRecords;
    private IDriverReceiver? receiver;
    private bool hasTail;
    private volatile bool isDiscarding;

    /// <param name="end">Reports the failure, if any, and whether EOF fell between complete records.</param>
    public BatchReader(System.IO.Stream stream, Socket? socket, Action<FailureCategory?, bool> end)
    {
        this.stream = stream;
        this.socket = socket;
        this.end = end;
        receiveNext = ReceiveNext;
    }

    public Socket? Socket => socket;

    public bool IsClosed => gate.IsClosed;

    public void Start(IDriverReceiver receiver, string name)
    {
        this.receiver = receiver;
        if (socket != null)
        {
            socketRecords = new RecordStream(LengthEnvelope.Instance);
            SocketSelector.Attach(this);
        }
        else
            new Thread(Read) { IsBackground = true, Name = name }.Start();
    }

    public void AttachWake(Action wake) => gate.SetWakeCallback(wake);

    public void SetPause(bool value) => gate.SetPause(value);

    /// <summary>Stops reading. The hub still receives the records already posted.</summary>
    public void Close() => gate.Close();

    /// <summary>Stops reading and drops the records already posted.</summary>
    public void Abort()
    {
        isDiscarding = true;
        gate.Close();
    }

    /// <summary>
    /// Called on the selector thread before polling. Returns true if the reader has ended and should be removed.
    /// </summary>
    public bool TryDrainTail(out FailureCategory? failure, out bool isEndOfStream)
    {
        failure = null;
        isEndOfStream = false;
        if (gate.IsClosed)
            return true;
        if (!hasTail || !gate.CanResume())
            return false;
        try
        {
            hasTail = !socketRecords!.Process(Array.Empty<byte>(), 0, Post, gate.NonBlocking);
            return gate.IsClosed;
        }
        catch (Exception error)
        {
            failure = Classify(error);
            return true;
        }
    }

    public bool CanPollSocket() => !hasTail && gate.CanRead(socketRecords!.UnreadBytes);

    /// <summary>
    /// Reads available bytes from a ready socket inline on the selector thread. Returns true if the reader has ended.
    /// </summary>
    public bool ReadSocketInline(
        byte[] buffer,
        int maxBytes,
        out FailureCategory? failure,
        out bool isEndOfStream
    )
    {
        failure = null;
        isEndOfStream = false;
        if (gate.IsClosed)
            return true;
        if (hasTail || !gate.CanRead(socketRecords!.UnreadBytes))
            return false;
        try
        {
            var count = socket!.Receive(buffer, 0, maxBytes, SocketFlags.None, out var error);
            if (error == SocketError.WouldBlock)
                return false;
            if (error != SocketError.Success)
            {
                failure = FailureCategory.Read;
                return true;
            }
            if (count == 0)
            {
                isEndOfStream = socketRecords.UnreadBytes == 0;
                if (!isEndOfStream)
                    failure = FailureCategory.Framing;
                return true;
            }
            hasTail = !socketRecords.Process(buffer, count, Post, gate.NonBlocking);
            return gate.IsClosed;
        }
        catch (Exception error)
        {
            failure = Classify(error);
            return true;
        }
    }

    public void FinishInline(FailureCategory? failure, bool isEndOfStream) =>
        end(failure, isEndOfStream);

    private void Read()
    {
        var records = new RecordStream(LengthEnvelope.Instance);
        var bytes = ArrayPool<byte>.Shared.Rent(ReadBytes);
        FailureCategory? failure = null;
        var isEndOfStream = false;
        try
        {
            while (gate.AwaitQuota(records.UnreadBytes))
            {
                var count = stream.Read(bytes, 0, ReadBytes);
                if (count == 0)
                {
                    isEndOfStream = records.UnreadBytes == 0;
                    if (!isEndOfStream)
                        failure = FailureCategory.Framing;
                    break;
                }
                if (!records.Process(bytes, count, Post, gate))
                    break;
            }
        }
        catch (Exception error)
        {
            // A custom stream can throw any exception. None may escape the reader thread.
            failure = Classify(error);
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(bytes);
        }
        end(failure, isEndOfStream);
    }

    /// <summary>Returns null for a disposed stream, which does not reveal who disposed it.</summary>
    private static FailureCategory? Classify(Exception error) =>
        error switch
        {
            StreamException _ => FailureCategory.Framing,
            ObjectDisposedException _ => null,
            _ => FailureCategory.Read,
        };

    private void Post(byte[] record)
    {
        var tail = inboxTail;
        var slot = tail & InboxMask;
        inbox[slot] = record;
        Volatile.Write(ref inboxTail, tail + 1);
        if (!receiver!.Hub.Post(receiveNext))
        {
            inbox[slot] = null;
            gate.Release(record.Length);
            gate.Close();
        }
    }

    private void ReceiveNext()
    {
        var head = inboxHead;
        if (head == Volatile.Read(ref inboxTail))
            return;
        var slot = head & InboxMask;
        var record = inbox[slot]!;
        inbox[slot] = null;
        Volatile.Write(ref inboxHead, head + 1);
        try
        {
            if (!isDiscarding)
                receiver!.Receive(record);
        }
        finally
        {
            gate.Release(record.Length);
        }
    }
}
