#nullable enable
using System;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Read;

public sealed class RecordStream
{
    public const int DefaultMaxRecordBytes = 64 * 1024 * 1024;

    private readonly IEnvelope envelope;
    private readonly int maxRecordBytes;
    private byte[] buffer = new byte[64 * 1024];
    private int start;
    private int end;
    private int scannedLength;

    public RecordStream(IEnvelope envelope, int maxRecordBytes = DefaultMaxRecordBytes)
    {
        this.envelope = envelope;
        this.maxRecordBytes = Math.Min(maxRecordBytes, envelope.MaxRecordBytes);
    }

    /// <exception cref="StreamException">An oversized or malformed record, after resetting the stream.</exception>
    public void Process(byte[] bytes, int count, Action<byte[]> receive)
    {
        if (end + count > buffer.Length)
        {
            var unread = end - start;
            var size = Math.Max(buffer.Length, unread + count);
            var larger =
                size > buffer.Length ? new byte[Math.Max(size, buffer.Length * 2)] : buffer;
            Array.Copy(buffer, start, larger, 0, unread);
            buffer = larger;
            start = 0;
            end = unread;
        }
        Array.Copy(bytes, 0, buffer, end, count);
        end += count;
        try
        {
            ReadRecords(receive);
        }
        catch (StreamException)
        {
            start = end = 0;
            throw;
        }
        if (start == end)
        {
            start = end = 0;
        }
    }

    private void ReadRecords(Action<byte[]> receive)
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
                break;
            }
            var record = new byte[span.Value.End - span.Value.Start];
            Array.Copy(buffer, span.Value.Start, record, 0, record.Length);
            start = span.Value.Next;
            receive(record);
        }
    }
}
