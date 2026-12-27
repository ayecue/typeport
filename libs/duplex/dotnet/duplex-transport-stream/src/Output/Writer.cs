#nullable enable
using System;
using System.Net.Sockets;
using System.Threading;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Owns one record at a time. Writes a small one directly while the socket is writable, and the others on a writer
/// thread, which posts their completion.
/// </summary>
internal sealed class BatchWriter
{
    /// <summary>The peer's reader refuses longer records.</summary>
    public const int MaxRecordBytes = RecordStream.DefaultMaxRecordBytes;

    /// <summary>
    /// Minimum free send buffer of a socket that polls as writable: the default low-water mark on
    /// macOS, the lowest of the supported platforms.
    /// </summary>
    private const int MinWritableBytes = 2048;

    private readonly System.IO.Stream stream;
    private readonly Socket? socket;
    private readonly string threadName;
    private readonly Action<FailureCategory?> end;
    private readonly object syncRoot = new();
    private readonly OutputRecord output = new();
    private IDriverReceiver? receiver;
    private byte[]? pendingRecord;
    private ulong pendingSequence;
    private long queuedBytes;
    private bool isOutstanding;
    private bool isNotificationRequested;
    private bool isClosing;
    private Thread? thread;

    /// <param name="end">Runs without a lock after the last write.</param>
    public BatchWriter(
        System.IO.Stream stream,
        Socket? socket,
        string threadName,
        Action<FailureCategory?> end
    )
    {
        this.stream = stream;
        this.socket = socket;
        this.threadName = threadName;
        this.end = end;
    }

    /// <summary>Counts a record until its write returns, which precedes its completion on the hub.</summary>
    public long QueuedBytes => Interlocked.Read(ref queuedBytes);

    public void Attach(IDriverReceiver receiver)
    {
        lock (syncRoot)
        {
            this.receiver = receiver;
        }
    }

    public bool HasWriteCapacity()
    {
        lock (syncRoot)
        {
            return !isOutstanding && !isClosing;
        }
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        lock (syncRoot)
        {
            if (receiver == null)
                return Submission.Fail(ErrorCode.ClosedChannel);
            // The disconnect that closed the writer ends this submission. A failure here would replace its cause.
            if (isClosing)
                return Submission.Pending;
            if (isOutstanding || record.Length > MaxRecordBytes)
                return Submission.Fail(ErrorCode.Overload);
            try
            {
                if (TryWriteDirectly(record))
                    return Submission.Complete;
                QueueRecord(record, sequence);
                return Submission.Pending;
            }
            catch (Exception)
            {
                // Part of the record may be written, so no other write may follow.
                isClosing = true;
            }
        }
        end(FailureCategory.Write);
        return Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
    }

    /// <summary>
    /// Also promises a notification between the end of a write and its completion on the hub, where the transport would
    /// otherwise wait for a timer.
    /// </summary>
    public bool TryRequestNotification()
    {
        lock (syncRoot)
        {
            if (isClosing || !isOutstanding)
                return false;
            return isNotificationRequested = true;
        }
    }

    /// <summary>Refuses further records. Returns true if a thread still writes the last one and then ends.</summary>
    public bool Close()
    {
        lock (syncRoot)
        {
            isClosing = true;
            Monitor.Pulse(syncRoot);
            return thread != null;
        }
    }

    /// <summary>Drops a record whose write has not begun. Another one counts until its write returns.</summary>
    public void Abort()
    {
        lock (syncRoot)
        {
            isClosing = true;
            if (pendingRecord != null)
            {
                pendingRecord = null;
                Interlocked.Exchange(ref queuedBytes, 0);
            }
            Monitor.Pulse(syncRoot);
        }
    }

    /// <summary>Waking the writer thread costs more than a small write. The caller must own the lock.</summary>
    private bool TryWriteDirectly(byte[] record)
    {
        if (socket == null || record.Length >= MinWritableBytes)
            return false;
        if (record.Length + output.Begin(record.Length) > MinWritableBytes)
            return false;
        if (!socket.Poll(0, SelectMode.SelectWrite))
            return false;
        output.Write(stream, record);
        return true;
    }

    /// <summary>The caller must own the lock.</summary>
    private void QueueRecord(byte[] record, ulong sequence)
    {
        pendingRecord = record;
        pendingSequence = sequence;
        isOutstanding = true;
        Interlocked.Exchange(ref queuedBytes, record.Length);
        if (thread != null)
        {
            Monitor.Pulse(syncRoot);
            return;
        }
        var writer = new Thread(Write) { IsBackground = true, Name = threadName };
        writer.Start();
        thread = writer;
    }

    /// <summary>
    /// Writes synchronously, because an asynchronous write makes the socket non-blocking and a
    /// synchronous read on another thread can then fail with a spurious timeout.
    /// </summary>
    private void Write()
    {
        FailureCategory? failure = null;
        while (failure == null && TakeRecord(out var sequence) is byte[] record)
        {
            failure = WriteRecord(record);
            HandleWrite(sequence, failure);
        }
        end(failure);
    }

    /// <summary>A custom stream can throw any exception. None may escape the writer thread.</summary>
    private FailureCategory? WriteRecord(byte[] record)
    {
        var stage = FailureCategory.Write;
        try
        {
            output.Begin(record.Length);
            output.Write(stream, record);
            stage = FailureCategory.Flush;
            stream.Flush();
            return null;
        }
        catch (Exception)
        {
            return stage;
        }
    }

    private void HandleWrite(ulong sequence, FailureCategory? failure)
    {
        IDriverReceiver target;
        lock (syncRoot)
        {
            // Closes before the count falls, so no direct write can follow a partial record.
            isClosing |= failure != null;
            Interlocked.Exchange(ref queuedBytes, 0);
            if (isClosing)
                return;
            target = receiver!;
        }
        target.Hub.Post(() => Complete(target, sequence));
    }

    private void Complete(IDriverReceiver target, ulong sequence)
    {
        bool isRequested;
        lock (syncRoot)
        {
            isOutstanding = false;
            isRequested = isNotificationRequested;
            isNotificationRequested = false;
        }
        // A task of its own, because the completion can run callbacks that throw.
        if (isRequested)
            target.Hub.Post(target.ResumeWrites);
        target.CompleteWrite(sequence);
    }

    /// <summary>Blocks until a record is queued. Returns null once the writer is closing and has none left.</summary>
    private byte[]? TakeRecord(out ulong sequence)
    {
        lock (syncRoot)
        {
            while (pendingRecord == null && !isClosing)
                Monitor.Wait(syncRoot);
            var record = pendingRecord;
            pendingRecord = null;
            sequence = pendingSequence;
            return record;
        }
    }
}
