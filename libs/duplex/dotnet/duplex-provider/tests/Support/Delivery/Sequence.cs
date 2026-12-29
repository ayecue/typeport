using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

internal sealed class Sequence(long deadline = long.MaxValue) : IDeliveryStrategy<int>
{
    private readonly Queue<(object Handle, long Now)> frames = new();

    public bool IsReady => frames.Count > 1 || (frames.Count > 0 && Deadline == long.MaxValue);
    public long Deadline { get; private set; } = deadline;
    public int Committed { get; private set; }
    public Action? OnAdvance { get; set; }

    public int Bind(object binding, int limit) => limit;

    public void Submit(IDeliverySubmission submission)
    {
        submission.Store(handle =>
        {
            frames.Enqueue((handle, submission.Now));
            Deadline = submission.Now;
        });
    }

    public void Select(Func<object, Selection> include)
    {
        if (!frames.TryPeek(out var first) || include(first.Handle) != Selection.Accepted)
            return;
        frames.Dequeue();
        Committed++;
        if (frames.TryPeek(out var next))
            Deadline = next.Now;
    }

    public void Advance(long now, Action<object> discard)
    {
        Deadline = long.MaxValue;
        OnAdvance?.Invoke();
    }

    public void Flush(object binding) { }

    public object? Invalidate(object binding, uint key) => null;

    public void Release(object binding)
    {
        frames.Clear();
        Deadline = long.MaxValue;
    }
}
