#nullable enable
namespace Typeport.Duplex.Internal.Network;

internal sealed class FrameRun<TRoute>
{
    public FrameRun(TRoute route, int end, int lastFrameStart)
    {
        Route = route;
        End = end;
        LastFrameStart = lastFrameStart;
    }

    public TRoute Route { get; }

    public int End { get; set; }

    public int LastFrameStart { get; set; }
}
