using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class CallbackStrategy(bool invalidHandle = false)
    : FirstValue,
        IDeliveryStrategy<int>
{
    bool IDeliveryStrategy.IsReady => true;
    long IDeliveryStrategy.Deadline => invalidHandle ? 0 : long.MaxValue;
    public Action? OnRelease { get; set; }
    public int Attempts { get; private set; }
    public bool CanSelect { get; set; }

    void IDeliveryStrategy.Release(object binding)
    {
        Release(binding);
        OnRelease?.Invoke();
    }

    void IDeliveryStrategy.Select(Func<object, Selection> include)
    {
        Assert.True(++Attempts <= 10, "A stalled strategy kept the hub busy");
        if (CanSelect)
            base.Select(include);
        else if (invalidHandle)
            Assert.Equal(Selection.Blocked, include(new object()));
    }
}
