#nullable enable
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class StrategyBinding
{
    public readonly IDeliveryStrategy Strategy;
    public readonly SliceRoute Route;
    public readonly object Id = new object();
    public int Limit;

    public StrategyBinding(IDeliveryStrategy strategy, SliceRoute route)
    {
        Strategy = strategy;
        Route = route;
    }
}
