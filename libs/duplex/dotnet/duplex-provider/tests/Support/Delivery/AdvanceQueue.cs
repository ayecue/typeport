using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests;

/// <summary>Each advance makes one frame ready.</summary>
internal sealed class AdvanceQueue : IDeliveryStrategy<int>
{
    private readonly Queue<object> frames = new();
    public bool IsReady { get; private set; }
    public long Deadline { get; private set; } = 10;
    public long SelectionDeadline { get; init; } = 10;
    public int Committed { get; private set; }
    public Action? OnAdvance { get; set; }

    public int Bind(object binding, int limit) => limit;

    public void Submit(IDeliverySubmission submission) => submission.Store(frames.Enqueue);

    public void Advance(long now, Action<object> discard)
    {
        IsReady = frames.Count != 0;
        OnAdvance?.Invoke();
    }

    public void Select(Func<object, Selection> include)
    {
        if (!frames.TryPeek(out var first) || include(first) != Selection.Accepted)
            return;
        frames.Dequeue();
        Deadline = SelectionDeadline;
        IsReady = false;
        Committed++;
    }

    public void Flush(object binding) { }

    public object? Invalidate(object binding, uint key) => null;

    public void Release(object binding) => frames.Clear();
}
