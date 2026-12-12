#nullable enable
using System;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Json.Envelope;

/// <summary>Frames each JSON record with a newline footer, and no header; compact JSON contains no newline.</summary>
public sealed class NewlineEnvelope : IEnvelope
{
    private const byte Newline = 0x0a;

    public static readonly NewlineEnvelope Instance = new();

    private NewlineEnvelope() { }

    public int MaxHeaderBytes => 0;

    public int MaxRecordBytes => int.MaxValue;

    public byte[] Footer { get; } = { Newline };

    public byte[] CreateHeader(int length) => Array.Empty<byte>();

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength)
    {
        var searchEnd = Math.Min(end, start + maxLength + 1);
        var newline = Array.IndexOf(bytes, Newline, start, searchEnd - start);

        if (newline >= 0)
        {
            return new RecordSpan(start, newline, newline + 1);
        }

        if (end - start > maxLength)
        {
            throw StreamException.CreateRecordSize(end - start, maxLength);
        }

        return null;
    }
}
