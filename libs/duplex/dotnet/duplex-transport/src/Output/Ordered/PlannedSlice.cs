#nullable enable
namespace Typeport.Duplex.Internal.Network;

internal readonly struct PlannedSlice<TRoute>
{
    public PlannedSlice(
        int outbox,
        TRoute route,
        int start,
        int end,
        int lastFrameStart,
        FragmentPiece piece
    )
    {
        Outbox = outbox;
        Route = route;
        Start = start;
        End = end;
        LastFrameStart = lastFrameStart;
        Piece = piece;
    }

    public int Outbox { get; }

    public TRoute Route { get; }

    public int Start { get; }

    public int End { get; }

    public int LastFrameStart { get; }

    public FragmentPiece Piece { get; }
}
