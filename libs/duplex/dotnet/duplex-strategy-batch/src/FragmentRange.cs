#nullable enable
using System;

namespace Typeport.Duplex.Strategy.Batch;

internal readonly struct FragmentRange
{
    public const int MinBytes = 16 * 1024;

    private FragmentRange(int start, int end, FragmentPiece piece)
    {
        Start = start;
        End = end;
        Piece = piece;
    }

    public int Start { get; }

    public int End { get; }

    public FragmentPiece Piece { get; }

    public static FragmentRange Create(int start, int size, int frameEnd)
    {
        var end = Math.Min(start + size, frameEnd);
        var piece = end == frameEnd ? FragmentPiece.LastPiece : FragmentPiece.Continuation;
        return new FragmentRange(start, end, piece);
    }
}
