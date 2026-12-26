#nullable enable
using System;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Read;

public sealed class RecordStream
{
    public const int DefaultMaxRecordBytes = 64 * 1024 * 1024;

    private const int InitialBufferBytes = 64 * 1024;

    /// <summary>A buffer up to this size stays allocated, so repeated records of its size don't grow it again.</summary>
    private const int MaxRetainedBufferBytes = 256 * 1024;

    private readonly IEnvelope envelope;
    private readonly int maxRecordBytes;
    private byte[] buffer = new byte[InitialBufferBytes];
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
        if (end + count > buffer.Length)
            MoveUnread(GetBufferSize(count));
        Array.Copy(bytes, 0, buffer, end, count);
        end += count;
        bool isAdmitted;
        try
        {
            isAdmitted = ReadRecords(receive, quota);
        }
        catch (StreamException)
        {
            start = end = 0;
            ReleaseExcess();
            throw;
        }
        if (start == end)
        {
            start = end = 0;
        }
        return isAdmitted;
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

    /// <summary>Doubles the buffer, but only up to the longest incomplete record and the read that completes it.</summary>
    private int GetBufferSize(int count)
    {
        var size = UnreadBytes + count;
        if (size <= buffer.Length)
            return buffer.Length;
        var maxSize = (long)maxRecordBytes + envelope.MaxHeaderBytes + count;
        return (int)Math.Max(size, Math.Min(buffer.Length * 2L, maxSize));
    }

    /// <summary>Runs before the next reservation, which can block.</summary>
    private void ReleaseExcess()
    {
        if (buffer.Length > MaxRetainedBufferBytes && UnreadBytes <= InitialBufferBytes)
            MoveUnread(InitialBufferBytes);
    }

    private void MoveUnread(int bufferSize)
    {
        var unreadBytes = UnreadBytes;
        var target = bufferSize == buffer.Length ? buffer : new byte[bufferSize];
        Array.Copy(buffer, start, target, 0, unreadBytes);
        buffer = target;
        start = 0;
        end = unreadBytes;
    }
}
