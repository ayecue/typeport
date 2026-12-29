using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex.Tests;

internal sealed class ScheduledTransport(string name, List<string> turns, int extraTurns = 0)
    : IScheduledTransport
{
    public bool HasFlushRequest { get; set; }
    public bool RequiresFlush { get; set; }
    public Action? OnFlush { get; set; }
    public Func<bool>? OnIdle { get; set; }
    public Action? OnWork { get; set; }

    public int HandleWork(int limit)
    {
        var count = Math.Min(extraTurns, limit);
        turns.Add($"{name}:{count}");
        extraTurns -= count;
        OnWork?.Invoke();
        return count;
    }

    public bool HasWork() => extraTurns > 0;

    public bool IsIdle() => OnIdle?.Invoke() ?? !RequiresFlush;

    public void Flush()
    {
        turns.Add(name);
        OnFlush?.Invoke();
    }
}
