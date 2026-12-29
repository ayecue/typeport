using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.TestSupport;

/// <summary>Stores one replaceable value until a flush.</summary>
internal sealed class SingleValue : IDeliveryStrategy<int>
{
    private object? pending;
    private object? owner;
    private uint key;
    private bool isFlushed;

    public bool IsReady => isFlushed && pending != null;

    public long Deadline => long.MaxValue;

    public int ReleaseCount { get; private set; }

    public Action? OnBind { get; set; }

    /// <summary>Runs after requesting storage and before the final storage check.</summary>
    public Action? OnSubmit { get; set; }

    public int Bind(object binding, int limit)
    {
        var callback = OnBind;
        OnBind = null;
        callback?.Invoke();
        return limit;
    }

    public void Submit(IDeliverySubmission submission)
    {
        if (pending != null && (owner != submission.Binding || key != submission.Key))
            throw submission.Reject();
        submission.Store(
            handle =>
            {
                pending = handle;
                owner = submission.Binding;
                key = submission.Key;
            },
            pending
        );
        var callback = OnSubmit;
        OnSubmit = null;
        callback?.Invoke();
    }

    public void Advance(long now, Action<object> discard) { }

    public void Flush(object binding) => isFlushed = true;

    public object? Invalidate(object binding, uint key)
    {
        if (owner != binding || this.key != key)
            return null;
        var handle = pending;
        pending = null;
        return handle;
    }

    public void Select(Func<object, Selection> include)
    {
        if (pending == null || include(pending) != Selection.Accepted)
            return;
        pending = null;
        isFlushed = false;
    }

    public void Release(object binding)
    {
        ReleaseCount++;
        if (owner == binding)
            pending = null;
    }
}
