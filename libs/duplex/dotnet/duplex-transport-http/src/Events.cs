#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace Typeport.Duplex.IO.Http;

public sealed class EventReader
{
    private static readonly UTF8Encoding Utf8 = new(false, true);
    private readonly int limit;
    private readonly int maxLine;
    private readonly MemoryStream line = new();
    private ulong? sequence;
    private byte[]? batch;

    public EventReader(int limit)
    {
        if (limit <= 0 || limit > Records.MaxLength)
            throw new ArgumentOutOfRangeException(nameof(limit));
        this.limit = limit;
        maxLine = (limit + 2) / 3 * 4 + 32;
    }

    public static byte[] Encode(ulong sequence, ArraySegment<byte> batch) =>
        Utf8.GetBytes(
            $"id: {Headers.FormatCursor(sequence)}\ndata: {Convert.ToBase64String(batch.Array!, batch.Offset, batch.Count)}\n\n"
        );

    public IEnumerable<(ulong Sequence, byte[] Batch)> Read(byte[] chunk, int count)
    {
        for (var start = 0; start < count; )
        {
            var end = Array.IndexOf(chunk, (byte)'\n', start, count - start);
            var length = (end < 0 ? count : end) - start;
            if (length > maxLine - line.Length)
                throw new InvalidDataException("Oversized event line");
            line.Write(chunk, start, length);
            if (end < 0)
                yield break;
            start = end + 1;
            var text = ReadLine();
            if (text.Length != 0)
                ReadField(text);
            else if (sequence.HasValue || batch != null)
            {
                if (!sequence.HasValue || batch == null)
                    throw new InvalidDataException("Incomplete event");
                yield return (sequence.Value, batch);
                sequence = null;
                batch = null;
            }
        }
    }

    public void Finish()
    {
        if (line.Length != 0 || sequence.HasValue || batch != null)
            throw new InvalidDataException("Truncated event");
    }

    private string ReadLine()
    {
        try
        {
            var text = Utf8.GetString(line.GetBuffer(), 0, (int)line.Length);
            line.SetLength(0);
            return text.EndsWith("\r", StringComparison.Ordinal)
                ? text.Substring(0, text.Length - 1)
                : text;
        }
        catch (DecoderFallbackException error)
        {
            throw new InvalidDataException("Invalid UTF-8", error);
        }
    }

    private void ReadField(string text)
    {
        if (text[0] == ':')
            return;
        if (!sequence.HasValue && text.StartsWith("id:", StringComparison.Ordinal))
        {
            sequence = Headers.ParseCursor(text.Substring(3));
            if (!sequence.HasValue || sequence == 0)
                throw new InvalidDataException("Invalid event ID");
            return;
        }
        if (batch != null || !text.StartsWith("data:", StringComparison.Ordinal))
            throw new InvalidDataException("Invalid event field");
        var value = text.Substring(5).Trim();
        foreach (var c in value)
            if (char.IsWhiteSpace(c))
                throw new InvalidDataException();
        try
        {
            batch = Convert.FromBase64String(value);
        }
        catch (FormatException error)
        {
            throw new InvalidDataException("Invalid Base64", error);
        }
        if (batch.Length == 0 || batch.Length > limit)
            throw new InvalidDataException("Invalid event length");
    }
}
