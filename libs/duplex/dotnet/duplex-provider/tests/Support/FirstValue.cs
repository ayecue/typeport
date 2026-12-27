using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal class FirstValue : IDeliveryStrategy<int>
{
    private object? candidate;
    private object? owner;
    private uint key;
    public bool IsReady => candidate != null;
    public long Deadline => long.MaxValue;
    public int Committed { get; private set; }
    public object? Pending => candidate;
    public Func<object, Selection>? LastSelection { get; private set; }
    public Action? OnBind { get; set; }
    public Action? OnSelection { get; set; }
    public int ReleaseCount { get; private set; }

    public int Bind(object binding, int limit)
    {
        var callback = OnBind;
        OnBind = null;
        callback?.Invoke();
        return limit;
    }

    public virtual void Submit(IDeliverySubmission submission)
    {
        if (candidate != null)
            throw submission.Reject();
        submission.Store(handle =>
        {
            if (candidate != null)
                throw submission.Reject();
            candidate = handle;
            owner = submission.Binding;
            key = submission.Key;
        });
    }

    public void Flush(object binding) { }

    public void Advance(long now, Action<object> discard) { }

    public object? Invalidate(object binding, uint key)
    {
        if (this.key != key || owner != binding)
            return null;
        var id = candidate;
        candidate = null;
        return id;
    }

    public void Select(Func<object, Selection> include)
    {
        LastSelection = include;
        if (candidate == null || include(candidate) != Selection.Accepted)
            return;
        candidate = null;
        Committed++;
        OnSelection?.Invoke();
    }

    public void Release(object binding)
    {
        ReleaseCount++;
        if (owner == binding)
            candidate = null;
    }
}
