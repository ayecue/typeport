#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.ExceptionServices;
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class HubRunner
{
    private readonly HubMailbox mailbox;
    private readonly FlushSet flushes;
    private readonly HubOwner owner;
    private readonly TurnBudget budget;
    private readonly DispatchCycle cycle;
    private readonly LifetimeRegistry lifetimes;
    public HubConnections Connections { get; } = new();
    private Exception? callbackFailure;
    private readonly TaskCompletionSource<Thread> exit = new(
        TaskCreationOptions.RunContinuationsAsynchronously
    );

    public HubRunner(
        HubMailbox mailbox,
        FlushSet flushes,
        HubOwner owner,
        TurnBudget budget,
        DispatchCycle cycle,
        LifetimeRegistry lifetimes
    )
    {
        this.mailbox = mailbox;
        this.flushes = flushes;
        this.owner = owner;
        this.budget = budget;
        this.cycle = cycle;
        this.lifetimes = lifetimes;
    }

    public bool RunReadyWork()
    {
        owner.BeginPump();
        try
        {
            return RunTasks();
        }
        finally
        {
            owner.EndPump();
        }
    }

    public bool RunReadyWork(int maxTasks, TimeSpan limit)
    {
        owner.BeginPump();
        try
        {
            budget.Begin(maxTasks, limit);
            return RunTasks();
        }
        finally
        {
            budget.End();
            owner.EndPump();
        }
    }

    private bool RunTasks()
    {
        var performedWork = false;
        while (!budget.IsExhausted())
        {
            if (flushes.IsFlushing)
            {
                budget.Spend();
                flushes.FlushNext();
                performedWork = true;
                continue;
            }
            var task = mailbox.TakeNextTask(budget);
            if (task != null)
            {
                budget.Spend();
                try
                {
                    task();
                    performedWork = true;
                }
                finally
                {
                    flushes.BeginTurn();
                }
            }
            else if (budget.IsExhausted())
                break;
            else if (flushes.HasPending())
                flushes.BeginTurn();
            else if (!mailbox.IsDrained())
                break;
            else if (lifetimes.Close())
            {
                // Cancellation callbacks can still write to a transport.
                budget.Spend();
                performedWork = true;
            }
            else
            {
                if (mailbox.TryCompleteStop())
                {
                    StopScheduling();
                    Connections.Abort();
                }
                break;
            }
        }
        return performedWork;
    }

    public Thread Start(string name)
    {
        var runner = new Thread(Run) { IsBackground = true, Name = name };
        owner.Transfer(runner);
        runner.Start();
        return runner;
    }

    private void Run()
    {
        do
        {
            try
            {
                RunReadyWork();
            }
            catch (Exception error)
            {
                // Retain one failure even if callbacks continue to fail faster than the application can observe them.
                callbackFailure ??= error;
            }
        } while (mailbox.WaitForWork(flushes));
        exit.SetResult(Thread.CurrentThread);
    }

    public void VerifyStop()
    {
        if (!owner.IsDedicated)
            owner.Verify();
    }

    private void StopScheduling()
    {
        budget.Stop();
        cycle.Stop();
        flushes.Stop();
    }

    public Task StopAsync(Action final, AggregateException? stopFailure = null)
    {
        Exception? failure = stopFailure;
        void Run(Action task)
        {
            try
            {
                task();
            }
            catch (Exception error)
            {
                failure = CombineFailures(failure, error);
            }
        }

        void Finish()
        {
            Run(final);
            Run(() => lifetimes.Close());
            // Awaited operations must see their resources closed before they resume.
            foreach (var task in mailbox.TakeRequiredTasks())
                Run(task);
            Run(Connections.Abort);
            mailbox.CompleteStop();
            StopScheduling();
        }

        async Task WaitForExit()
        {
            var thread = await exit.Task.ConfigureAwait(false);
            thread.Join();
            var error = CombineFailures(callbackFailure, failure);
            if (error != null)
                ExceptionDispatchInfo.Capture(error).Throw();
        }

        if (owner.IsDedicated)
        {
            mailbox.QueueStop(Finish);
            return WaitForExit();
        }
        // A manual stop can run inside an existing turn. In either case callbacks
        // must not pump tasks that the final action is about to discard.
        var beganPump = owner.TryBeginPump();
        try
        {
            Finish();
        }
        finally
        {
            if (beganPump)
                owner.EndPump();
        }
        return failure == null ? Task.CompletedTask : Task.FromException(failure);
    }

    private static Exception? CombineFailures(Exception? first, Exception? second) =>
        first == null ? second
        : second == null ? first
        : new AggregateException(ListFailures(first).Concat(ListFailures(second)));

    // Flattening a nested aggregate would move its failures behind later ones.
    private static IEnumerable<Exception> ListFailures(Exception error) =>
        error is AggregateException aggregate
            ? aggregate.Flatten().InnerExceptions
            : new[] { error };
}
