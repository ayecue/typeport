#nullable enable
namespace Typeport.Duplex.Strategy;

public sealed class FrameRun<TRoute>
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
