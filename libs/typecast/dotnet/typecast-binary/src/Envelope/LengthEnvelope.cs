#nullable enable
using System;
using Typeport.Typecast.Core.Envelope;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Envelope;

/// <summary>Frames each binary record with a header of its length as a varuint, and no footer.</summary>
public sealed class LengthEnvelope : IResolvableEnvelope
{
    private const int MaxBytes = 4;

    public static readonly LengthEnvelope Instance = new();

    private LengthEnvelope() { }

    public int MaxHeaderBytes => MaxBytes;

    public int MaxRecordBytes => (1 << (7 * MaxBytes)) - 1;

    public byte[] Footer { get; } = Array.Empty<byte>();

    public byte[] CreateHeader(int length)
    {
        var writer = new BinaryWriter(8);
        WriteHeader(writer, length);
        return writer.ToArray();
    }

    /// <summary>Appends a record length to a reusable writer.</summary>
    public void WriteHeader(BinaryWriter writer, int length)
    {
        if (length < 0 || length > MaxRecordBytes)
        {
            throw new ArgumentOutOfRangeException(
                nameof(length),
                length,
                "the record exceeds the length header limit"
            );
        }

        writer.WriteLength(length);
    }

    public int? ResolveRecordSize(byte[] bytes, int start, int end, int maxLength)
    {
        long length = 0;
        var index = start;
        while (index < end && index - start < MaxBytes)
        {
            var current = bytes[index];
            length |= (long)(current & 0x7f) << (7 * (index - start));
            index++;
            if ((current & 0x80) != 0)
            {
                continue;
            }
            if (length > maxLength)
            {
                throw StreamException.CreateRecordSize(length, maxLength);
            }
            return (index - start) + (int)length;
        }
        if (index - start >= MaxBytes)
        {
            throw StreamException.CreateHeaderSize(MaxBytes);
        }
        return null;
    }

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength)
    {
        long length = 0;
        var index = start;
        while (index < end && index - start < MaxBytes)
        {
            var current = bytes[index];
            length |= (long)(current & 0x7f) << (7 * (index - start));
            index++;
            if ((current & 0x80) != 0)
            {
                continue;
            }
            if (length > maxLength)
            {
                throw StreamException.CreateRecordSize(length, maxLength);
            }
            var recordEnd = index + (int)length;
            return recordEnd > end ? null : new RecordSpan(index, recordEnd, recordEnd);
        }
        if (index - start >= MaxBytes)
        {
            throw StreamException.CreateHeaderSize(MaxBytes);
        }
        return null;
    }
}
