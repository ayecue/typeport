using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class OverdueStrategy : FirstValue, IDeliveryStrategy<int>
{
    long IDeliveryStrategy.Deadline => 5;
    public int Advances { get; private set; }
    public Action? OnAdvance { get; init; }

    void IDeliveryStrategy.Advance(long now, Action<object> discard)
    {
        Assert.True(++Advances <= 16, "Overdue strategy kept the hub busy");
        OnAdvance?.Invoke();
    }
}
