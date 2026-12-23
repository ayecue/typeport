#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;

namespace Typeport.Duplex;

public sealed class Hub
{
    private const int MaxMessagesPerCycle = 1024;
    private const int MaxMessagesPerTurn = 16;
    private const long MaxCycleMilliseconds = 1;

    private readonly object gate = new object();
    private readonly Queue<Action> tasks = new Queue<Action>();
    private readonly List<Timer> timers = new List<Timer>();
    private readonly List<Transport> toFlush = new List<Transport>();
    private readonly Queue<Transport> transportsWithWork = new Queue<Transport>();
    private readonly Func<long> clock;
    private long nextTimerDue = long.MaxValue;
    private bool isTimerNext;
    private Thread? thread;
    private bool stopSignal;
    private int receiveDepth;
    private bool isCycleActive;
    private bool isCycleScheduled;

    public Hub(Func<long>? clock = null)
    {
        if (clock == null)
        {
            var stopwatch = Stopwatch.StartNew();
            clock = () => stopwatch.ElapsedMilliseconds;
        }
        this.clock = clock;
    }

    public long Now => clock();

    public bool IsCurrent => thread == null || Thread.CurrentThread == thread;

    public void Post(Action task)
    {
        lock (gate)
        {
            tasks.Enqueue(task);
            Monitor.Pulse(gate);
        }
    }

    public IDisposable Schedule(long delay, Action task) => AddTimer(delay, null, task);

    public IDisposable ScheduleInterval(long period, Action task) => AddTimer(period, period, task);

    private Timer AddTimer(long delay, long? period, Action task)
    {
        var timer = new Timer(this, Now + Math.Max(delay, 0), period, task);
        lock (gate)
        {
            timers.Add(timer);
            nextTimerDue = Math.Min(nextTimerDue, timer.Due);
            Monitor.Pulse(gate);
        }
        return timer;
    }

    internal void HandleWrite(Transport transport)
    {
        if (!toFlush.Contains(transport))
        {
            toFlush.Add(transport);
        }
    }

    internal void BeginReceive() => receiveDepth++;

    /// <summary>Runs a cycle immediately unless the previous one yielded to the tasks posted before it.</summary>
    internal void EndReceive()
    {
        receiveDepth--;
        if (receiveDepth == 0 && !isCycleActive && !isCycleScheduled)
        {
            RunCycle();
        }
    }

    internal void AddTransportWithWork(Transport transport)
    {
        transportsWithWork.Enqueue(transport);
        if (receiveDepth == 0 && !isCycleActive)
        {
            ScheduleCycle();
        }
    }

    private void ScheduleCycle()
    {
        if (isCycleScheduled)
        {
            return;
        }
        isCycleScheduled = true;
        Post(() =>
        {
            isCycleScheduled = false;
            RunCycle();
        });
    }

    private void RunCycle()
    {
        if (isCycleActive || transportsWithWork.Count == 0)
        {
            return;
        }
        isCycleActive = true;
        try
        {
            var deadline = Now + MaxCycleMilliseconds;
            var handledCount = 0;
            do
            {
                var transport = transportsWithWork.Dequeue();
                try
                {
                    handledCount += transport.HandleWork(
                        Math.Min(MaxMessagesPerTurn, MaxMessagesPerCycle - handledCount),
                        deadline
                    );
                }
                finally
                {
                    if (transport.HasWork)
                    {
                        transportsWithWork.Enqueue(transport);
                    }
                }
            } while (
                transportsWithWork.Count > 0 && handledCount < MaxMessagesPerCycle && Now < deadline
            );
        }
        finally
        {
            isCycleActive = false;
            if (transportsWithWork.Count > 0)
            {
                ScheduleCycle();
            }
        }
    }

    /// <summary>Alternates between tasks and due timers, so neither can delay the other indefinitely.</summary>
    private Action? TakeNextTask()
    {
        lock (gate)
        {
            var task = isTimerNext || tasks.Count == 0 ? TakeDueTimerTask() : null;
            isTimerNext = task == null;
            return task ?? (tasks.Count > 0 ? tasks.Dequeue() : null);
        }
    }

    private Action? TakeDueTimerTask()
    {
        var now = Now;
        if (now < nextTimerDue)
        {
            return null;
        }
        Timer? earliest = null;
        foreach (var timer in timers)
        {
            if (earliest == null || timer.Due < earliest.Due)
            {
                earliest = timer;
            }
        }
        if (earliest == null || earliest.Due > now)
        {
            // The timer that was due next has been disposed.
            nextTimerDue = earliest?.Due ?? long.MaxValue;
            return null;
        }
        if (earliest.Period == null)
        {
            timers.Remove(earliest);
        }
        return earliest.Fire(now);
    }

    public bool RunReadyWork()
    {
        var performedWork = false;
        for (; ; )
        {
            var task = TakeNextTask();
            if (task == null)
            {
                if (toFlush.Count == 0)
                {
                    return performedWork;
                }
                Flush();
                performedWork = true;
                continue;
            }
            task();
            Flush();
            performedWork = true;
        }
    }

    private void Flush()
    {
        var transports = toFlush.ToArray();
        toFlush.Clear();
        foreach (var transport in transports)
        {
            transport.Flush();
            if (!transport.IsIdle)
            {
                HandleWrite(transport);
            }
        }
    }

    public Thread Start(string name = "duplex hub")
    {
        var runner = new Thread(Run) { IsBackground = true, Name = name };
        thread = runner;
        runner.Start();
        return runner;
    }

    public void Stop()
    {
        lock (gate)
        {
            stopSignal = true;
            Monitor.Pulse(gate);
        }
    }

    private void Run()
    {
        for (; ; )
        {
            RunReadyWork();
            lock (gate)
            {
                if (stopSignal)
                {
                    return;
                }
                if (tasks.Count > 0 || toFlush.Count > 0)
                {
                    continue;
                }
                var wait =
                    nextTimerDue == long.MaxValue
                        ? Timeout.Infinite
                        : (int)Math.Min(Math.Max(nextTimerDue - Now, 0), int.MaxValue);
                if (wait != 0)
                {
                    Monitor.Wait(gate, wait);
                }
            }
        }
    }

    private sealed class Timer : IDisposable
    {
        private readonly Hub hub;
        private readonly Action task;

        public Timer(Hub hub, long due, long? period, Action task)
        {
            this.hub = hub;
            Due = due;
            Period = period;
            this.task = task;
        }

        public long Due { get; private set; }

        public long? Period { get; }

        /// <summary>Skips missed interval executions because consecutive health checks would find no activity in between.</summary>
        public Action Fire(long now)
        {
            if (Period != null)
            {
                var period = Math.Max(Period.Value, 1);
                var next = Due + period;
                Due = next > now ? next : now + period;
            }
            return task;
        }

        public void Dispose()
        {
            lock (hub.gate)
            {
                hub.timers.Remove(this);
            }
        }
    }
}
