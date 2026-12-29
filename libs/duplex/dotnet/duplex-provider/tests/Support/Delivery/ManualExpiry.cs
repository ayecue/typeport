using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class ManualExpiry : IDeliveryStrategy<int>
{
    private bool ready;
    public object? Pending { get; private set; }
    public bool IsReady => ready && Pending != null;
    public long Deadline => 5;
    public List<long> Advances { get; } = [];

    public int Bind(object binding, int limit) => limit;

    public void Submit(IDeliverySubmission submission) =>
        submission.Store(handle => Pending = handle, Pending);

    public void Advance(long now, Action<object> discard)
    {
        Advances.Add(now);
        if (now < 100 || Pending == null)
            return;
        discard(Pending);
        Pending = null;
    }

    public void Select(Func<object, Selection> include)
    {
        if (Pending != null && include(Pending) == Selection.Accepted)
            Pending = null;
    }

    public void Flush(object binding) => ready = true;

    public object? Invalidate(object binding, uint key)
    {
        var pending = Pending;
        Pending = null;
        return pending;
    }

    public void Release(object binding) => Pending = null;
}
