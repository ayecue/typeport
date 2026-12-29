#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using System.Threading.Tasks.Sources;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

// Only the slot is shared. The owner releases it before publishing an outcome.
// A synchronous owner operation needs neither a mailbox task nor a promise. Dedicated hubs reuse
// a pooled ManualResetValueTaskSourceCore<T> across sequential awaits to avoid per-item TCS/Task
// allocations; manual hubs use TaskCompletionSource<T> so synchronous RunReadyWork() settles AsTask()
// immediately on the owner thread. On-hub awaits resume back onto the hub mailbox (falling back to
// the thread pool if the hub is stopping) so stream handlers stay on-hub across credit waits without
// altering scheduling for off-hub callers or custom synchronization contexts.
internal sealed class Operation<T>
{
    private sealed class FallbackState(
        Action<object?> continuation,
        object? state,
        SynchronizationContext? context,
        TaskScheduler? scheduler,
        bool flowExecution
    )
    {
        public Action<object?> Continuation { get; } = continuation;
        public object? State { get; } = state;
        public SynchronizationContext? Context { get; } = context;
        public TaskScheduler? Scheduler { get; } = scheduler;
        public bool FlowExecution { get; } = flowExecution;
    }

    private sealed class PooledSource : IValueTaskSource<T>, IValueTaskSource
    {
        private static readonly Action<object?> dispatchToHub = static state =>
            ((PooledSource)state!).DispatchToHub();
        private static readonly WaitCallback runOnThreadPool = static state =>
            ((PooledSource)state!).InvokeHubContinuation();
        private static readonly Action<object?> dispatchFallback = static state =>
            DispatchFallback((FallbackState)state!);
        private static readonly SendOrPostCallback postFallback = static state =>
        {
            var fallback = (FallbackState)state!;
            fallback.Continuation(fallback.State);
        };
        private static readonly WaitCallback runFallback = static state =>
        {
            var fallback = (FallbackState)state!;
            fallback.Continuation(fallback.State);
        };

        private ManualResetValueTaskSourceCore<T> core;
        private readonly Action invokeHubContinuation;
        private Hub? resumeHub;
        private Action<object?>? hubContinuation;
        private object? hubState;
        private int inUse;

        public PooledSource() => invokeHubContinuation = InvokeHubContinuation;

        public short Version => core.Version;

        public bool TryAcquire(Hub? hub)
        {
            if (Interlocked.CompareExchange(ref inUse, 1, 0) != 0)
                return false;
            resumeHub = hub;
            core.RunContinuationsAsynchronously = hub == null;
            return true;
        }

        public void SetResult(T value) => core.SetResult(value);

        public void SetException(Exception error) => core.SetException(error);

        public ValueTaskSourceStatus GetStatus(short token) => core.GetStatus(token);

        public void OnCompleted(
            Action<object?> continuation,
            object? state,
            short token,
            ValueTaskSourceOnCompletedFlags flags
        )
        {
            if (resumeHub == null)
            {
                core.OnCompleted(continuation, state, token, flags);
                return;
            }
            var useContext = (flags & ValueTaskSourceOnCompletedFlags.UseSchedulingContext) != 0;
            var flowExecution = (flags & ValueTaskSourceOnCompletedFlags.FlowExecutionContext) != 0;
            var syncContext = useContext ? SynchronizationContext.Current : null;
            var scheduler = useContext ? TaskScheduler.Current : TaskScheduler.Default;
            if (
                useContext
                && !flowExecution
                && syncContext == null
                && ReferenceEquals(scheduler, TaskScheduler.Default)
            )
            {
                hubContinuation = continuation;
                hubState = state;
                core.OnCompleted(dispatchToHub, this, token, ValueTaskSourceOnCompletedFlags.None);
                return;
            }
            var fallback = new FallbackState(
                continuation,
                state,
                syncContext,
                ReferenceEquals(scheduler, TaskScheduler.Default) ? null : scheduler,
                flowExecution
            );
            core.OnCompleted(
                dispatchFallback,
                fallback,
                token,
                flowExecution
                    ? ValueTaskSourceOnCompletedFlags.FlowExecutionContext
                    : ValueTaskSourceOnCompletedFlags.None
            );
        }

        T IValueTaskSource<T>.GetResult(short token)
        {
            try
            {
                return core.GetResult(token);
            }
            finally
            {
                Reset();
            }
        }

        void IValueTaskSource.GetResult(short token)
        {
            try
            {
                core.GetResult(token);
            }
            finally
            {
                Reset();
            }
        }

        private void Reset()
        {
            resumeHub = null;
            core.Reset();
            Volatile.Write(ref inUse, 0);
        }

        private void DispatchToHub()
        {
            var hub = resumeHub;
            if (hub != null && hub.TryPost(invokeHubContinuation, isAwaited: true))
                return;
            ThreadPool.UnsafeQueueUserWorkItem(runOnThreadPool, this);
        }

        private void InvokeHubContinuation()
        {
            var continuation = hubContinuation!;
            var state = hubState;
            hubContinuation = null;
            hubState = null;
            continuation(state);
        }

        private static void DispatchFallback(FallbackState fallback)
        {
            if (fallback.Context != null)
                fallback.Context.Post(postFallback, fallback);
            else if (fallback.Scheduler != null)
                Task.Factory.StartNew(
                    static state =>
                    {
                        var item = (FallbackState)state!;
                        item.Continuation(item.State);
                    },
                    fallback,
                    CancellationToken.None,
                    TaskCreationOptions.DenyChildAttach,
                    fallback.Scheduler
                );
            else if (fallback.FlowExecution)
                ThreadPool.QueueUserWorkItem(runFallback, fallback);
            else
                ThreadPool.UnsafeQueueUserWorkItem(runFallback, fallback);
        }
    }

    private static readonly object synchronous = new();

    private readonly object postSync = new();
    private readonly Action runPosted;
    private PooledSource? cached;
    private object? slot;
    private Action? pendingRun;
    private object? pendingSource;
    private Exception? synchronousError;
    private T synchronousResult = default!;
    private bool completed;

    public Operation() => runPosted = RunPosted;

    internal object PostSync => postSync;

    public bool IsPending => Volatile.Read(ref slot) != null;

    public bool TryStart() => Interlocked.CompareExchange(ref slot, synchronous, null) == null;

    public ValueTask<T> GetResult(Hub hub)
    {
        if (!completed)
        {
            if (hub.IsDedicated())
            {
                var source = AcquirePooledSource(hub, out var token);
                Volatile.Write(ref slot, source);
                return new ValueTask<T>(source, token);
            }
            var tcs = CreateSource();
            Volatile.Write(ref slot, tcs);
            return new ValueTask<T>(tcs.Task);
        }
        var result = synchronousResult;
        var error = synchronousError;
        synchronousResult = default!;
        synchronousError = null;
        completed = false;
        Volatile.Write(ref slot, null);
        if (error is OperationCanceledException cancellation)
        {
            var source = CreateSource();
            source.TrySetCanceled(cancellation.CancellationToken);
            return new ValueTask<T>(source.Task);
        }
        return error == null
            ? new ValueTask<T>(result)
            : new ValueTask<T>(Task.FromException<T>(error));
    }

    public ValueTask GetVoidResult(Hub hub)
    {
        if (!completed)
        {
            if (hub.IsDedicated())
            {
                var source = AcquirePooledSource(hub, out var token);
                Volatile.Write(ref slot, source);
                return new ValueTask(source, token);
            }
            var tcs = CreateSource();
            Volatile.Write(ref slot, tcs);
            return new ValueTask(tcs.Task);
        }
        var error = synchronousError;
        synchronousResult = default!;
        synchronousError = null;
        completed = false;
        Volatile.Write(ref slot, null);
        if (error is OperationCanceledException cancellation)
        {
            var source = CreateSource();
            source.TrySetCanceled(cancellation.CancellationToken);
            return new ValueTask(source.Task);
        }
        return error == null ? default : new ValueTask(Task.FromException(error));
    }

    public ValueTask<T> Post(Hub hub, Action run)
    {
        object source;
        ValueTask<T> task;
        lock (postSync)
        {
            if (Volatile.Read(ref slot) != null)
                return new ValueTask<T>(Task.FromException<T>(CreateOverlap()));
            if (hub.IsDedicated())
            {
                var pooled = AcquirePooledSource(null, out var token);
                source = pooled;
                task = new ValueTask<T>(pooled, token);
            }
            else
            {
                var tcs = CreateSource();
                source = tcs;
                task = new ValueTask<T>(tcs.Task);
            }
            pendingRun = run;
            pendingSource = source;
            if (Interlocked.CompareExchange(ref slot, source, null) != null)
            {
                pendingRun = null;
                pendingSource = null;
                return new ValueTask<T>(Task.FromException<T>(CreateOverlap()));
            }
        }
        PostToHub(hub, source);
        return task;
    }

    /// <summary>Caller must hold <see cref="PostSync"/>.</summary>
    internal object? TryBeginPostVoid(Hub hub, Action run, out ValueTask task)
    {
        if (Volatile.Read(ref slot) != null)
        {
            task = new ValueTask(Task.FromException(CreateOverlap()));
            return null;
        }
        object source;
        if (hub.IsDedicated())
        {
            var pooled = AcquirePooledSource(null, out var token);
            source = pooled;
            task = new ValueTask(pooled, token);
        }
        else
        {
            var tcs = CreateSource();
            source = tcs;
            task = new ValueTask(tcs.Task);
        }
        pendingRun = run;
        pendingSource = source;
        if (Interlocked.CompareExchange(ref slot, source, null) != null)
        {
            pendingRun = null;
            pendingSource = null;
            task = new ValueTask(Task.FromException(CreateOverlap()));
            return null;
        }
        return source;
    }

    internal void PostToHub(Hub hub, object source)
    {
        if (hub.TryPost(runPosted, isAwaited: true))
            return;
        if (Interlocked.CompareExchange(ref slot, null, source) == source)
            FailSource(source, ChannelException.CreateChannelEnd(ErrorCode.ClosedChannel));
    }

    private void RunPosted()
    {
        var source = Volatile.Read(ref pendingSource);
        var run = Volatile.Read(ref pendingRun);
        if (source != null && Volatile.Read(ref slot) == source)
        {
            Volatile.Write(ref pendingSource, null);
            Volatile.Write(ref pendingRun, null);
            run?.Invoke();
        }
    }

    private PooledSource AcquirePooledSource(Hub? resumeHub, out short token)
    {
        var source = cached;
        if (source == null || !source.TryAcquire(resumeHub))
        {
            source = new PooledSource();
            source.TryAcquire(resumeHub);
            cached = source;
        }
        token = source.Version;
        return source;
    }

    public void Complete(T value)
    {
        if (slot == synchronous)
        {
            synchronousResult = value;
            completed = true;
            return;
        }
        var target = Interlocked.Exchange(ref slot, null);
        if (target is PooledSource pooled)
            pooled.SetResult(value);
        else if (target is TaskCompletionSource<T> tcs)
            tcs.TrySetResult(value);
    }

    public void Fail(Exception error)
    {
        if (slot == synchronous)
        {
            if (completed)
                return;
            synchronousError = error;
            completed = true;
            return;
        }
        var target = Interlocked.Exchange(ref slot, null);
        if (target != null)
            FailSource(target, error);
    }

    private static void FailSource(object source, Exception error)
    {
        if (source is PooledSource pooled)
            pooled.SetException(error);
        else if (source is TaskCompletionSource<T> tcs)
        {
            if (error is OperationCanceledException cancelError)
                tcs.TrySetCanceled(cancelError.CancellationToken);
            else
                tcs.TrySetException(error);
        }
    }

    public static InvalidOperationException CreateOverlap() =>
        new InvalidOperationException("Await the previous stream operation first.");

    public static TaskCompletionSource<T> CreateSource() =>
        new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
}
