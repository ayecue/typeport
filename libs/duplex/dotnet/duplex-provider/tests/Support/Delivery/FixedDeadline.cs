using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

/// <summary>Stores one replaceable frame and a deadline that no operation changes.</summary>
internal sealed class FixedDeadline(bool isReady = false) : IDeliveryStrategy<int>
{
    private object? pending;
    public bool IsReady => isReady && pending != null;
    public long Deadline => 10;
    public int Advances { get; private set; }
    public int Committed { get; private set; }
    public Action? OnAdvance { get; set; }

    public int Bind(object binding, int limit) => limit;

    public void Submit(IDeliverySubmission submission) =>
        submission.Store(handle => pending = handle, pending);

    public void Advance(long now, Action<object> discard)
    {
        Assert.True(++Advances <= 16, "An overdue strategy kept the hub busy");
        OnAdvance?.Invoke();
    }

    public void Select(Func<object, Selection> include)
    {
        if (pending == null || include(pending) != Selection.Accepted)
            return;
        pending = null;
        Committed++;
    }

    public void Flush(object binding) { }

    public object? Invalidate(object binding, uint key) => null;

    public void Release(object binding) => pending = null;
}
