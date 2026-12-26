#nullable enable
using System;
using System.IO;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Stream.Read;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.IO.Http;

public static class Records
{
    public const int MaxLength = RecordStream.DefaultMaxRecordBytes;
    public const int DefaultLimit = 16 * 1024 * 1024;

    public static int Measure(ulong value)
    {
        var size = 1;
        while ((value >>= 7) != 0)
            size++;
        return size;
    }

    /// <summary>Omit the sequence for a POST. Both prefixes count against the byte limit.</summary>
    public static int GetCapacity(int available, ulong? sequence = null)
    {
        var bounded = Math.Clamp(available, 0, MaxLength + LengthEnvelope.Instance.MaxHeaderBytes);
        var length = bounded - Measure((ulong)bounded);
        // Removing the prefix may cross a varuint boundary.
        if (length + 1 + Measure((ulong)(length + 1)) <= bounded)
            length++;
        return Math.Max(
            0,
            Math.Min(MaxLength, length) - (sequence.HasValue ? Measure(sequence.Value) : 0)
        );
    }

    public static byte[] Encode(byte[] batch, ulong? sequence = null)
    {
        var prefix = sequence.HasValue ? Measure(sequence.Value) : 0;
        if (sequence == 0 || batch.Length == 0 || batch.Length > MaxLength - prefix)
            throw new InvalidDataException();
        var length = batch.Length + prefix;
        var writer = new BinaryWriter(length + Measure((ulong)length));
        LengthEnvelope.Instance.WriteHeader(writer, length);
        if (sequence.HasValue)
            writer.WriteVaruint(sequence.Value);
        writer.WriteRaw(batch);
        return writer.Size == writer.Buffer.Length ? writer.Buffer : writer.ToArray();
    }

    public static ArraySegment<byte> ReadBatch(byte[] body, int offset, int end)
    {
        try
        {
            var span = LengthEnvelope.Instance.FindRecord(body, offset, end, MaxLength);
            if (!span.HasValue || span.Value.Start == span.Value.End)
                throw new InvalidDataException();
            return new ArraySegment<byte>(
                body,
                span.Value.Start,
                span.Value.End - span.Value.Start
            );
        }
        catch (StreamException error)
        {
            throw new InvalidDataException("Invalid POST record", error);
        }
    }
}
