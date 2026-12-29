#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;

namespace Typeport.Duplex.Internal.Scheduler;

// The mailbox monitor protects all access, including cancellation.
internal sealed class TimerSchedule
{
    private readonly List<TimerRegistration> timers = new();
    private long nextDue = long.MaxValue;

    public int Count => timers.Count;

    public void Add(TimerRegistration timer)
    {
        timers.Add(timer);
        nextDue = Math.Min(nextDue, timer.Due);
    }

    public void Remove(TimerRegistration timer)
    {
        if (timers.Remove(timer) && timer.Due == nextDue)
            UpdateDeadline();
    }

    public void Clear()
    {
        timers.Clear();
        nextDue = long.MaxValue;
    }

    public int GetWait(long now) =>
        nextDue == long.MaxValue
            ? Timeout.Infinite
            : (int)Math.Min(Math.Max(nextDue - now, 0), int.MaxValue);

    private void UpdateDeadline()
    {
        nextDue = long.MaxValue;
        foreach (var timer in timers)
            nextDue = Math.Min(nextDue, timer.Due);
    }

    public Action? TakeDueTask(long now)
    {
        if (now < nextDue || timers.Count == 0)
            return null;
        for (var index = 0; index < timers.Count; index++)
        {
            var timer = timers[index];
            if (timer.Due != nextDue)
                continue;
            if (timer.Period == null)
                timers.RemoveAt(index);
            var task = timer.Fire(now);
            UpdateDeadline();
            return task;
        }
        return null;
    }
}
