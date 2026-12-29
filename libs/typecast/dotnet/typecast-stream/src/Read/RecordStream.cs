#nullable enable
using System;
using System.Buffers;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Read;

public sealed class RecordStream
{
    public const int DefaultMaxRecordBytes = 64 * 1024 * 1024;

    private const int InitialBufferBytes = 64 * 1024;

    /// <summary>A buffer up to this size stays rented across calls so repeated records don't churn the pool.</summary>
    private const int MaxRetainedBufferBytes = 256 * 1024;

    private readonly IEnvelope envelope;
    private readonly int maxRecordBytes;
    private byte[] buffer = Array.Empty<byte>();
    private bool isBufferRented;
    private int start;
    private int end;
    private int scannedLength;

    public RecordStream(IEnvelope envelope, int maxRecordBytes = DefaultMaxRecordBytes)
    {
        this.envelope = envelope;
        this.maxRecordBytes = Math.Min(maxRecordBytes, envelope.MaxRecordBytes);
    }

    /// <summary>The input received since the last complete record.</summary>
    public int UnreadBytes => end - start;

    /// <exception cref="StreamException">An oversized or malformed record, after resetting the stream.</exception>
    public void Process(byte[] bytes, int count, Action<byte[]> receive) =>
        ProcessInput(bytes, count, receive, null);

    /// <summary>
    /// Reserves each record in <paramref name="quota"/>. Releases it again if the allocation fails or
    /// <paramref name="receive"/> throws; once that returns, releasing the record is up to the receiver. Returns false
    /// once the quota refuses, and retains that record and the remaining input for the next call.
    /// </summary>
    /// <exception cref="StreamException">An oversized or malformed record, after resetting the stream.</exception>
    public bool Process(byte[] bytes, int count, Action<byte[]> receive, IRecordQuota quota) =>
        ProcessInput(bytes, count, receive, quota);

    private bool ProcessInput(byte[] bytes, int count, Action<byte[]> receive, IRecordQuota? quota)
    {
        // Fast path: when no unread bytes are buffered, scan the incoming array directly and only
        // rent/allocate an internal buffer if a tail or partial record remains.
        if (start == end)
        {
            return count == 0 || ProcessDirect(bytes, count, receive, quota);
        }
        return ProcessBuffer(bytes, count, receive, quota);
    }

    private bool ProcessBuffer(byte[] bytes, int count, Action<byte[]> receive, IRecordQuota? quota)
    {
        bool isAdmitted;
        try
        {
            if (count > 0)
            {
                if (end + count > buffer.Length)
                    MoveUnread(GetBufferSize(count));
                Array.Copy(bytes, 0, buffer, end, count);
                end += count;
            }
            isAdmitted = ReadRecords(receive, quota);
        }
        catch (StreamException)
        {
            ResetBuffer();
            throw;
        }
        if (start == end)
        {
            start = end = 0;
            ReleaseExcess();
        }
        return isAdmitted;
    }

    private bool ProcessDirect(byte[] bytes, int count, Action<byte[]> receive, IRecordQuota? quota)
    {
        try
        {
            var span = envelope.FindRecord(bytes, 0, count, maxRecordBytes);
            if (span == null)
            {
                if (count > (long)maxRecordBytes + envelope.MaxHeaderBytes)
                {
                    throw StreamException.CreateRecordSize(count, maxRecordBytes);
                }
                CopyPartialRecord(bytes, 0, count);
                return true;
            }
            var length = span.Value.End - span.Value.Start;
            if (quota != null && !quota.TryReserve(length))
            {
                CopyUnreadBytes(bytes, 0, count);
                return false;
            }
            try
            {
                var record = new byte[length];
                Array.Copy(bytes, span.Value.Start, record, 0, record.Length);
                var tailStart = span.Value.Next;
                if (tailStart < count)
                {
                    // Secure any trailing bytes before invoking the callback so caller buffer reuse,
                    // reentrant Process calls, and receiver exceptions all see independent FIFO state
                    // without parsing a potentially malformed trailing header.
                    CopyUnreadBytes(bytes, tailStart, count - tailStart);
                }
                receive(record);
            }
            catch
            {
                quota?.Release(length);
                throw;
            }
            if (start == end)
            {
                return true;
            }
            var isAdmitted = ReadRecords(receive, quota);
            if (start == end)
            {
                start = end = 0;
                ReleaseExcess();
            }
            return isAdmitted;
        }
        catch (StreamException)
        {
            ResetBuffer();
            throw;
        }
    }

    private void CopyUnreadBytes(byte[] bytes, int offset, int length)
    {
        var targetSize = Math.Max(length, InitialBufferBytes);
        if (buffer.Length < targetSize)
        {
            ReturnBuffer();
            AllocateBuffer(targetSize);
        }
        Array.Copy(bytes, offset, buffer, 0, length);
        start = 0;
        end = length;
        scannedLength = 0;
    }

    private void CopyPartialRecord(byte[] bytes, int offset, int length)
    {
        var targetSize = Math.Max(length, InitialBufferBytes);
        if (envelope is IResolvableEnvelope resolvable)
        {
            var frameSize = resolvable.ResolveRecordSize(
                bytes,
                offset,
                offset + length,
                maxRecordBytes
            );
            // Only pre-allocate a large record once at least half of it has arrived.
            if (
                frameSize.HasValue
                && frameSize.Value > targetSize
                && frameSize.Value <= length * 2L
            )
            {
                targetSize = frameSize.Value;
            }
        }
        if (buffer.Length < targetSize)
        {
            ReturnBuffer();
            AllocateBuffer(targetSize);
        }
        Array.Copy(bytes, offset, buffer, 0, length);
        start = 0;
        end = length;
        scannedLength = length;
    }

    private bool ReadRecords(Action<byte[]> receive, IRecordQuota? quota)
    {
        for (; ; )
        {
            var previousLength = scannedLength;
            scannedLength = 0;
            var span =
                previousLength > 0 && envelope is IResumableEnvelope resumable
                    ? resumable.ResumeRecord(buffer, start, end, maxRecordBytes, previousLength)
                    : envelope.FindRecord(buffer, start, end, maxRecordBytes);
            if (span == null)
            {
                if (end - start > (long)maxRecordBytes + envelope.MaxHeaderBytes)
                {
                    throw StreamException.CreateRecordSize(end - start, maxRecordBytes);
                }
                scannedLength = end - start;
                return true;
            }
            var length = span.Value.End - span.Value.Start;
            if (quota != null && !quota.TryReserve(length))
            {
                return false;
            }
            try
            {
                var record = new byte[length];
                Array.Copy(buffer, span.Value.Start, record, 0, record.Length);
                start = span.Value.Next;
                receive(record);
            }
            catch
            {
                quota?.Release(length);
                throw;
            }
            ReleaseExcess();
        }
    }

    /// <summary>Grows the buffer with received input, reserving the exact framed size once half has arrived.</summary>
    private int GetBufferSize(int count)
    {
        var unread = UnreadBytes;
        var size = unread + count;
        if (size <= buffer.Length)
            return buffer.Length;
        int? frameSize = null;
        if (envelope is IResolvableEnvelope resolvable)
        {
            frameSize = resolvable.ResolveRecordSize(buffer, start, end, maxRecordBytes);
            if (
                frameSize.HasValue
                && frameSize.Value >= size
                && frameSize.Value <= Math.Max((long)InitialBufferBytes, size * 2L)
            )
            {
                return frameSize.Value;
            }
        }
        var maxSize = (long)maxRecordBytes + envelope.MaxHeaderBytes + count;
        var ceiling =
            frameSize.HasValue && frameSize.Value >= size
                ? Math.Min(frameSize.Value, maxSize)
                : maxSize;
        var doubled = Math.Max((long)InitialBufferBytes, buffer.Length * 2L);
        return (int)Math.Max(size, Math.Min(doubled, ceiling));
    }

    /// <summary>Runs before the next reservation, which can block.</summary>
    private void ReleaseExcess()
    {
        if (buffer.Length > MaxRetainedBufferBytes && UnreadBytes <= InitialBufferBytes)
        {
            if (UnreadBytes == 0)
            {
                ReturnBuffer();
                start = end = 0;
            }
            else
            {
                MoveUnread(InitialBufferBytes);
            }
        }
    }

    private void MoveUnread(int bufferSize)
    {
        var unreadBytes = UnreadBytes;
        if (bufferSize <= buffer.Length && buffer.Length <= MaxRetainedBufferBytes)
        {
            Array.Copy(buffer, start, buffer, 0, unreadBytes);
            start = 0;
            end = unreadBytes;
            return;
        }
        var previous = buffer;
        var previousRented = isBufferRented;
        AllocateBuffer(bufferSize);
        Array.Copy(previous, start, buffer, 0, unreadBytes);
        if (previousRented && previous.Length > 0)
        {
            ArrayPool<byte>.Shared.Return(previous);
        }
        start = 0;
        end = unreadBytes;
    }

    private void AllocateBuffer(int size)
    {
        if (size <= MaxRetainedBufferBytes)
        {
            buffer = ArrayPool<byte>.Shared.Rent(size);
            isBufferRented = true;
        }
        else
        {
            buffer = new byte[size];
            isBufferRented = false;
        }
    }

    private void ResetBuffer()
    {
        start = end = 0;
        scannedLength = 0;
        ReleaseExcess();
    }

    private void ReturnBuffer()
    {
        if (buffer.Length > 0)
        {
            if (isBufferRented)
            {
                ArrayPool<byte>.Shared.Return(buffer);
                isBufferRented = false;
            }
            buffer = Array.Empty<byte>();
        }
    }
}
