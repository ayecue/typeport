#nullable enable
using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex;

public sealed class Hub
{
    private readonly Func<long> clock;
    private readonly HubMailbox mailbox;
    private readonly FlushSet flushes = new();
    private readonly HubOwner owner = new();
    private readonly HubRunner runner;
    private readonly DispatchCycle cycle;
    private readonly CancellationTokenSource stopSource = new();

    /// <summary>The calling thread owns the hub unless <see cref="Start"/> selects a dedicated thread.</summary>
    public Hub(Func<long>? clock = null)
        : this(clock, Stopwatch.GetTimestamp) { }

    internal Hub(Func<long>? clock, Func<long> getTimestamp)
    {
        if (clock == null)
        {
            var stopwatch = Stopwatch.StartNew();
            clock = () => stopwatch.ElapsedMilliseconds;
        }
        this.clock = clock;
        mailbox = new HubMailbox(clock);
        Budget = new TurnBudget(getTimestamp);
        cycle = new DispatchCycle(this);
        runner = new HubRunner(mailbox, flushes, owner, Budget, cycle, Lifetimes);
    }

    public long Now => clock();

    public bool IsCurrent => owner.IsCurrent();

    /// <summary>
    /// Canceled when the hub starts to stop. Callbacks run on the stopping thread, may post cleanup and must not block.
    /// </summary>
    public CancellationToken StopToken => stopSource.Token;

    internal TurnBudget Budget { get; }

    internal LifetimeRegistry Lifetimes { get; } = new();

    /// <summary>Accepts tasks from any thread. Returns false once the hub has stopped.</summary>
    public bool Post(Action task) => mailbox.Post(task);

    /// <summary>
    /// Posts an application operation. Returns false from the start of a stop, when only cleanup may still be posted.
    /// <see cref="StopAsync"/> runs a queued operation that a caller awaits after closing registered lifetimes.
    /// </summary>
    internal bool TryPost(Action operation, bool isAwaited = false) =>
        mailbox.TryPost(operation, isAwaited);

    /// <summary>
    /// Posts cleanup that <see cref="StopAsync"/> doesn't discard. It runs after the final action and lifetime
    /// callbacks, if it hasn't run before.
    /// </summary>
    internal bool PostCleanup(Action task) => mailbox.Post(task, isRequired: true);

    public IDisposable Schedule(long delay, Action task) => mailbox.AddTimer(delay, null, task);

    public IDisposable ScheduleInterval(long period, Action task) =>
        mailbox.AddTimer(period, period, task);

    /// <summary>Runs until no work is ready. Requires the owning thread, outside the hub's own tasks.</summary>
    public bool RunReadyWork() => runner.RunReadyWork();

    /// <summary>
    /// Counts posts, timers, transport flushes and dispatched messages against <paramref name="maxTasks"/>.
    /// Checks <paramref name="budget"/> before each unit. A task that has started can exceed the budget.
    /// </summary>
    public bool RunReadyWork(int maxTasks, TimeSpan budget)
    {
        if (maxTasks <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxTasks));
        if (budget <= TimeSpan.Zero)
            throw new ArgumentOutOfRangeException(nameof(budget));
        return runner.RunReadyWork(maxTasks, budget);
    }

    /// <summary>
    /// Runs the hub on its own thread. Call it before creating a transport. A failed callback does not stop peer
    /// work. <see cref="StopAsync"/> reports the first such failure.
    /// </summary>
    public Thread Start(string name = "duplex hub") => runner.Start(name);

    /// <summary>
    /// Refuses new posts once the tasks before this call have run, and stops after all accepted ones. Calls and
    /// requests that are still open then end as closed. A manual hub needs another <see cref="RunReadyWork()"/>.
    /// </summary>
    public void Stop()
    {
        if (!mailbox.TryBeginStop())
            return;
        try
        {
            stopSource.Cancel();
        }
        finally
        {
            mailbox.QueueStop(null);
        }
    }

    /// <summary>
    /// Runs <paramref name="final"/> on the owner and stops directly after it, discarding later work. A manual hub runs
    /// it before returning and needs no further <see cref="RunReadyWork()"/>. Calls and requests still open after it
    /// then end as closed. After required cleanup, the hub aborts remaining transports.
    /// A dedicated hub reports the first callback failure after exiting,
    /// together with any failures from stop callbacks, the final action and the cleanup after it.
    /// </summary>
    public Task StopAsync(Action final)
    {
        runner.VerifyStop();
        if (!mailbox.TryBeginStop())
            return Task.FromException(
                new InvalidOperationException("the hub is stopping or has stopped")
            );
        try
        {
            stopSource.Cancel();
        }
        catch (AggregateException error)
        {
            // A failed callback must not prevent the final action.
            return runner.StopAsync(final, error);
        }
        return runner.StopAsync(final);
    }

    internal void VerifyOwner() => owner.Verify();

    internal HubOwner Owner => owner;

    internal void Register(Transport transport) => runner.Connections.Register(transport);

    /// <summary>True from the start of a stop, before <see cref="StopToken"/> is canceled.</summary>
    internal bool IsStopping => mailbox.IsStopping;

    /// <summary>The inner exception distinguishes a refusal from other failures of the application.</summary>
    internal InvalidOperationException CreateRefusal() =>
        new("The hub is stopping.", new OperationCanceledException(StopToken));

    internal void HandleWrite(IScheduledTransport transport) => flushes.Add(transport);

    internal void BeginReceive() => cycle.BeginReceive();

    internal void EndReceive() => cycle.EndReceive();

    internal void AddTransportWithWork(IScheduledTransport transport) =>
        cycle.AddTransportWithWork(transport);
}
