#nullable enable
using System;
using Typeport.Typecast.Core.Envelope;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Envelope;

/// <summary>Frames each binary record with a header of its length as a prefix varuint, and no footer.</summary>
public sealed class LengthEnvelope : IResolvableEnvelope
{
    private const int MaxBytes = 4;

    private static readonly long[] MinCanonical = { 0, 128, 16_384, 2_097_152 };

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

    private static bool TryReadHeader(
        byte[] bytes,
        int start,
        int end,
        int maxLength,
        out int headerLen,
        out int length
    )
    {
        headerLen = 0;
        length = 0;
        if (start >= end)
        {
            return false;
        }

        var first = bytes[start];
        var tail =
            first < 0x80 ? 0
            : first < 0xc0 ? 1
            : first < 0xe0 ? 2
            : first < 0xf0 ? 3
            : 4;
        if (tail >= MaxBytes)
        {
            throw StreamException.CreateHeaderSize(MaxBytes);
        }

        headerLen = 1 + tail;
        if (start + headerLen > end)
        {
            return false;
        }

        long decoded = tail switch
        {
            0 => first,
            1 => (first & 0x3f) | (bytes[start + 1] << 6),
            2 => (first & 0x1f) | ((bytes[start + 1] | (bytes[start + 2] << 8)) << 5),
            _ => (first & 0x0f)
                | ((bytes[start + 1] | (bytes[start + 2] << 8) | (bytes[start + 3] << 16)) << 4),
        };

        if (decoded < MinCanonical[tail])
        {
            throw StreamException.CreateHeaderSize(MaxBytes);
        }

        if (decoded > maxLength)
        {
            throw StreamException.CreateRecordSize(decoded, maxLength);
        }

        length = (int)decoded;
        return true;
    }

    public int? ResolveRecordSize(byte[] bytes, int start, int end, int maxLength)
    {
        if (!TryReadHeader(bytes, start, end, maxLength, out var headerLen, out var length))
        {
            return null;
        }
        return headerLen + length;
    }

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength)
    {
        if (!TryReadHeader(bytes, start, end, maxLength, out var headerLen, out var length))
        {
            return null;
        }
        var payloadStart = start + headerLen;
        var recordEnd = payloadStart + length;
        return recordEnd > end ? null : new RecordSpan(payloadStart, recordEnd, recordEnd);
    }
}
