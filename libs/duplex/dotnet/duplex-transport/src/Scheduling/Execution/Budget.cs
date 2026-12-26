#nullable enable
using System;
using System.Diagnostics;

namespace Typeport.Duplex.Internal.Scheduler;

/// <summary>Limits one call of <see cref="Hub.RunReadyWork(int, TimeSpan)"/>, across its tasks and the messages they dispatch.</summary>
internal sealed class TurnBudget
{
    private readonly Func<long> getTimestamp;
    private bool isLimited;
    private bool isStopped;
    private long? cycleDeadline;
    private bool isDelegated;
    private int taskQuota;
    private long deadline;

    public TurnBudget(Func<long> getTimestamp) => this.getTimestamp = getTimestamp;

    public void Begin(int maxTasks, TimeSpan limit)
    {
        deadline = GetDeadline(limit);
        taskQuota = maxTasks;
        isDelegated = false;
        isLimited = true;
    }

    public void End() => isLimited = isDelegated = false;

    private long GetDeadline(TimeSpan limit)
    {
        var start = getTimestamp();
        var ticks = Math.Ceiling(limit.TotalSeconds * Stopwatch.Frequency);
        return ticks >= long.MaxValue - start ? long.MaxValue : start + Math.Max((long)ticks, 1);
    }

    public void BeginCycle() => cycleDeadline = GetDeadline(TimeSpan.FromMilliseconds(1));

    public void EndCycle() => cycleDeadline = null;

    public void Stop() => isStopped = true;

    public bool IsExhausted()
    {
        if (isStopped || (isLimited && !isDelegated && taskQuota == 0))
            return true;
        if (!isLimited && !cycleDeadline.HasValue)
            return false;
        var now = getTimestamp();
        return (isLimited && now >= deadline) || now >= cycleDeadline;
    }

    public void Spend()
    {
        if (!isLimited)
            return;
        if (isDelegated)
            isDelegated = false;
        else
            taskQuota--;
    }

    /// <summary>Lets the first message use the unit of the task that only resumes dispatch.</summary>
    public void Delegate() => isDelegated = isLimited;

    public void EndDelegation() => isDelegated = false;
}
