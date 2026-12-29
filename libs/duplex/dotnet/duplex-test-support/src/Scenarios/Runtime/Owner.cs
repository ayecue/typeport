using System.Collections.Concurrent;

namespace Typeport.Duplex.TestSupport;

/// <summary>Runs the hub and its handlers on the thread of the test, under a manual clock.</summary>
internal sealed class ScenarioOwner : SynchronizationContext, IDisposable
{
    private readonly ConcurrentQueue<(SendOrPostCallback Run, object? State)> continuations = new();
    private readonly SynchronizationContext? previous = Current;
    private long now;

    public ScenarioOwner()
    {
        Hub = TransportSetup.CreateHub(() => now);
        SetSynchronizationContext(this);
    }

    public Hub Hub { get; }

    /// <summary>
    /// A task completed under a custom context schedules the continuations that ignore it on the
    /// thread pool. An asynchronous handler exits this context before returning, so it
    /// settles on this thread.
    /// </summary>
    public static void Leave() => SetSynchronizationContext(null);

    public override void Post(SendOrPostCallback run, object? state) =>
        continuations.Enqueue((run, state));

    public override SynchronizationContext CreateCopy() => this;

    public void RunReadyWork()
    {
        while (RunContinuations() | Hub.RunReadyWork()) { }
    }

    public void Advance(long milliseconds)
    {
        RunReadyWork();
        for (var end = now + milliseconds; now < end; )
        {
            now++;
            RunReadyWork();
        }
    }

    public T Complete<T>(ValueTask<T> operation)
    {
        if (!operation.IsCompleted)
        {
            RunReadyWork();
        }
        return operation.IsCompleted
            ? operation.GetAwaiter().GetResult()
            : throw new InvalidOperationException("the operation is still waiting");
    }

    public void Complete(ValueTask operation)
    {
        if (!operation.IsCompleted)
        {
            RunReadyWork();
        }
        if (!operation.IsCompleted)
        {
            throw new InvalidOperationException("the operation is still waiting");
        }
        operation.GetAwaiter().GetResult();
    }

    public void Dispose() => SetSynchronizationContext(previous);

    private bool RunContinuations()
    {
        var performedWork = false;
        while (continuations.TryDequeue(out var continuation))
        {
            SetSynchronizationContext(this);
            continuation.Run(continuation.State);
            performedWork = true;
        }
        SetSynchronizationContext(this);
        return performedWork;
    }
}
