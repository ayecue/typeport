#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class HubMailbox
{
    private readonly object gate = new();
    private Queue<(Action Run, bool IsRequired)> tasks = new();
    private Queue<(Action Run, bool IsRequired)> localTasks = new();
    private readonly TimerSchedule timers = new();
    private readonly Func<long> clock;
    private int timerCount;
    private bool isWaiting;
    private bool isTimerNext;
    private bool isStopping;
    private bool isClosed;
    private bool isStopped;

    public HubMailbox(Func<long> clock) => this.clock = clock;

    /// <param name="isRequired">Retains the task for <see cref="TakeRequiredTasks"/> if a stop discards the others.</param>
    public bool Post(Action task, bool isRequired = false)
    {
        lock (gate)
        {
            if (isClosed)
                return false;
            Enqueue(task, isRequired);
            return true;
        }
    }

    /// <summary>Refuses operations after <see cref="TryBeginStop"/>. <see cref="Post"/> stays open for cleanup.</summary>
    public bool TryPost(Action operation, bool isAwaited)
    {
        lock (gate)
        {
            if (isStopping)
                return false;
            Enqueue(operation, isAwaited);
            return true;
        }
    }

    public bool IsStopping
    {
        get
        {
            lock (gate)
            {
                return isStopping;
            }
        }
    }

    // Claim the stop before notifying callbacks, which can themselves call Stop.
    public bool TryBeginStop()
    {
        lock (gate)
        {
            if (isStopping)
                return false;
            isStopping = true;
            return true;
        }
    }

    private void Enqueue(Action task, bool isRequired = false)
    {
        tasks.Enqueue((task, isRequired));
        if (isWaiting)
        {
            isWaiting = false;
            Monitor.Pulse(gate);
        }
    }

    public IDisposable AddTimer(long delay, long? period, Action task)
    {
        var timer = new TimerRegistration(this, clock() + Math.Max(delay, 0), period, task);
        lock (gate)
        {
            if (!isClosed)
            {
                timers.Add(timer);
                Volatile.Write(ref timerCount, timers.Count);
                if (isWaiting)
                {
                    isWaiting = false;
                    Monitor.Pulse(gate);
                }
            }
        }
        return timer;
    }

    public void RemoveTimer(TimerRegistration timer)
    {
        lock (gate)
        {
            timers.Remove(timer);
            Volatile.Write(ref timerCount, timers.Count);
        }
    }

    /// <summary>Alternates between tasks and due timers, so neither can delay the other indefinitely.</summary>
    public Action? TakeNextTask(TurnBudget budget)
    {
        if (budget.IsExhausted())
            return null;
        // Drain hub-local swapped tasks without locking when no timers need to be polled.
        if (
            localTasks.Count > 0
            && (isClosed || Volatile.Read(ref timerCount) == 0 || !isTimerNext)
        )
        {
            isTimerNext = true;
            return localTasks.Dequeue().Run;
        }
        lock (gate)
        {
            var checkTimers =
                !isClosed && (isTimerNext || (localTasks.Count == 0 && tasks.Count == 0));
            var now = checkTimers ? clock() : 0;
            if (budget.IsExhausted())
                return null;
            if (checkTimers && timers.Count > 0)
            {
                var due = timers.TakeDueTask(now);
                Volatile.Write(ref timerCount, timers.Count);
                if (due != null)
                {
                    isTimerNext = false;
                    return due;
                }
            }
            isTimerNext = true;
            if (localTasks.Count == 0 && tasks.Count > 0)
                (localTasks, tasks) = (tasks, localTasks);
        }
        return localTasks.Count > 0 ? localTasks.Dequeue().Run : null;
    }

    /// <summary>
    /// The tasks before the close can still post cleanup, but a task that posts itself again cannot delay the stop
    /// indefinitely.
    /// </summary>
    public void QueueStop(Action? final)
    {
        lock (gate)
        {
            Enqueue(final ?? Close);
        }
    }

    private void Close()
    {
        lock (gate)
        {
            isClosed = true;
            timers.Clear();
            Volatile.Write(ref timerCount, 0);
        }
    }

    /// <summary>Returns true once a stop has closed the mailbox and every accepted post has run.</summary>
    public bool IsDrained()
    {
        // Only the owner closes the mailbox and checks for completion.
        if (!isClosed || localTasks.Count != 0)
            return false;
        lock (gate)
        {
            return tasks.Count == 0;
        }
    }

    /// <summary>Discards the queued tasks and returns the ones among them that must still run.</summary>
    public List<Action> TakeRequiredTasks()
    {
        lock (gate)
        {
            // Once we take the final set, a successful post would promise work that cannot run.
            isClosed = true;
            var requiredTasks = new List<Action>();
            foreach (var task in localTasks)
                if (task.IsRequired)
                    requiredTasks.Add(task.Run);
            localTasks.Clear();
            foreach (var task in tasks)
                if (task.IsRequired)
                    requiredTasks.Add(task.Run);
            tasks.Clear();
            return requiredTasks;
        }
    }

    /// <summary>Stops once every accepted post has run.</summary>
    public bool TryCompleteStop()
    {
        if (!isClosed || localTasks.Count != 0)
            return false;
        lock (gate)
        {
            if (!isClosed || localTasks.Count != 0 || tasks.Count != 0)
                return false;
            CompleteStop();
            return true;
        }
    }

    public void CompleteStop()
    {
        lock (gate)
        {
            isStopping = isClosed = isStopped = true;
            localTasks.Clear();
            tasks.Clear();
            timers.Clear();
            Volatile.Write(ref timerCount, 0);
        }
    }

    public bool WaitForWork(FlushSet flushes)
    {
        lock (gate)
        {
            if (isStopped)
                return false;
            if (CanWait(flushes))
            {
                var wait = timers.GetWait(clock());
                // A custom clock can queue work and pulse this monitor before we start waiting.
                if (wait != 0 && CanWait(flushes))
                {
                    isWaiting = true;
                    try
                    {
                        Monitor.Wait(gate, wait);
                    }
                    finally
                    {
                        isWaiting = false;
                    }
                }
            }
            return true;
        }
    }

    private bool CanWait(FlushSet flushes) =>
        localTasks.Count == 0 && tasks.Count == 0 && !isClosed && !flushes.HasPending();
}
