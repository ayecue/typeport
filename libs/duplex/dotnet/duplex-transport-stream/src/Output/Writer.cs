#nullable enable
using System;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Owns one record at a time. Writes a small one directly while the socket is writable, larger socket writes
/// asynchronously on the thread pool, and non-socket writes on a writer thread.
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
    private byte[]? pendingRemainder;
    private ulong pendingSequence;
    private long queuedBytes;
    private bool isOutstanding;
    private bool isNotificationRequested;
    private bool isClosing;
    private bool isWritingAsync;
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
                if (TryWriteDirectly(record, out var remainder))
                    return Submission.Complete;
                QueueRecord(record, remainder, sequence);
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

    /// <summary>Refuses further records. Returns true if a writer still writes the last one and then ends.</summary>
    public bool Close()
    {
        lock (syncRoot)
        {
            isClosing = true;
            Monitor.Pulse(syncRoot);
            return thread != null || isWritingAsync;
        }
    }

    /// <summary>Drops a record whose write has not begun. Another one counts until its write returns.</summary>
    public void Abort()
    {
        lock (syncRoot)
        {
            isClosing = true;
            if (pendingRecord != null || pendingRemainder != null)
            {
                pendingRecord = null;
                pendingRemainder = null;
                Interlocked.Exchange(ref queuedBytes, 0);
            }
            Monitor.Pulse(syncRoot);
        }
    }

    /// <summary>Waking the writer costs more than a small write. The caller must own the lock.</summary>
    private bool TryWriteDirectly(byte[] record, out byte[]? remainder)
    {
        remainder = null;
        if (socket == null || record.Length >= MinWritableBytes)
            return false;
        var total = output.PrepareJoined(record);
        if (total > MinWritableBytes)
            return false;
        var byteCount = socket.Send(output.Buffer, 0, total, SocketFlags.None, out var error);
        if (error == SocketError.Success && byteCount == total)
            return true;
        if (error == SocketError.WouldBlock || (error == SocketError.Success && byteCount == 0))
            return false;
        if (error == SocketError.Success && byteCount > 0)
        {
            var tailLength = total - byteCount;
            remainder = new byte[tailLength];
            Buffer.BlockCopy(output.Buffer, byteCount, remainder, 0, tailLength);
            return false;
        }
        throw new SocketException((int)error);
    }

    /// <summary>The caller must own the lock.</summary>
    private void QueueRecord(byte[] record, byte[]? remainder, ulong sequence)
    {
        if (remainder != null)
        {
            pendingRemainder = remainder;
            Interlocked.Exchange(ref queuedBytes, remainder.Length);
        }
        else
        {
            pendingRecord = record;
            Interlocked.Exchange(ref queuedBytes, record.Length);
        }
        pendingSequence = sequence;
        isOutstanding = true;
        if (socket != null)
        {
            if (!isWritingAsync)
            {
                isWritingAsync = true;
                _ = Task.Run(WriteSocketAsync);
            }
            return;
        }
        if (thread != null)
        {
            Monitor.Pulse(syncRoot);
            return;
        }
        var writer = new Thread(Write) { IsBackground = true, Name = threadName };
        writer.Start();
        thread = writer;
    }

    private async Task WriteSocketAsync()
    {
        FailureCategory? failure = null;
        var shouldEnd = false;
        while (true)
        {
            byte[]? record;
            byte[]? remainder;
            ulong sequence;
            lock (syncRoot)
            {
                record = pendingRecord;
                pendingRecord = null;
                remainder = pendingRemainder;
                pendingRemainder = null;
                sequence = pendingSequence;
                if (record == null && remainder == null)
                {
                    isWritingAsync = false;
                    shouldEnd = isClosing;
                    break;
                }
            }
            failure =
                remainder != null
                    ? await WriteRawAsync(remainder).ConfigureAwait(false)
                    : await WriteRecordAsync(record!).ConfigureAwait(false);
            HandleWrite(sequence, failure);
            if (failure != null)
            {
                lock (syncRoot)
                {
                    isWritingAsync = false;
                }
                shouldEnd = true;
                break;
            }
        }
        if (shouldEnd)
            end(failure);
    }

    private async ValueTask<FailureCategory?> WriteRawAsync(byte[] bytes)
    {
        var stage = FailureCategory.Write;
        try
        {
#if NET8_0_OR_GREATER
            await stream.WriteAsync(bytes.AsMemory()).ConfigureAwait(false);
#else
            await stream.WriteAsync(bytes, 0, bytes.Length).ConfigureAwait(false);
#endif
            stage = FailureCategory.Flush;
            await stream.FlushAsync().ConfigureAwait(false);
            return null;
        }
        catch (Exception)
        {
            return stage;
        }
    }

    private async ValueTask<FailureCategory?> WriteRecordAsync(byte[] record)
    {
        var stage = FailureCategory.Write;
        try
        {
            output.Begin(record.Length);
            await output.WriteAsync(stream, record).ConfigureAwait(false);
            stage = FailureCategory.Flush;
            await stream.FlushAsync().ConfigureAwait(false);
            return null;
        }
        catch (Exception)
        {
            return stage;
        }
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
