#nullable enable

namespace Typeport.Typecast.Core.Envelope;

/// <summary><c>Start..End</c> is the payload; <c>Next</c> is the offset after the footer.</summary>
public readonly struct RecordSpan
{
    public RecordSpan(int start, int end, int next)
    {
        Start = start;
        End = end;
        Next = next;
    }

    public int Start { get; }

    public int End { get; }

    public int Next { get; }
}
