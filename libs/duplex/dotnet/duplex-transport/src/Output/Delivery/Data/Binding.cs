#nullable enable
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class StrategyBinding
{
    public readonly IDeliveryStrategy Strategy;
    public readonly SliceRoute Route;
    public readonly object Id;
    public readonly int Limit;
    public bool IsReleased;

    public StrategyBinding(IDeliveryStrategy strategy, SliceRoute route, object id, int limit)
    {
        Strategy = strategy;
        Route = route;
        Id = id;
        Limit = limit;
    }
}
