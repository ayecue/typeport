using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class SelectionStrategy : IDeliveryStrategy<int>
{
    private object? handle;
    public Action<IDeliverySubmission>? OnSubmit { get; set; }
    public object? Pending => handle;
    public int Accepted { get; private set; }
    public Exception? Failure { get; set; }
    public bool IsReady => handle != null;
    public long Deadline => long.MaxValue;

    public int Bind(object binding, int limit) => limit;

    public void Submit(IDeliverySubmission submission)
    {
        if (OnSubmit != null)
            OnSubmit(submission);
        else
            submission.Store(Commit, handle);
    }

    public void Commit(object next) => handle = next;

    public void Flush(object binding) { }

    public void Advance(long now, Action<object> discard) { }

    public object? Invalidate(object binding, uint key) => null;

    public void Release(object binding) => handle = null;

    public void Select(Func<object, Selection> include)
    {
        Assert.Equal(Selection.Accepted, include(handle!));
        handle = null;
        Accepted++;
        if (Failure != null)
            throw Failure;
    }
}
