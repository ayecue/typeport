#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

// Only the slot is shared. The owner releases it before publishing an outcome.
// A synchronous owner operation needs neither a mailbox task nor a promise.
internal sealed class Operation<T>
{
    private static readonly TaskCompletionSource<T> synchronous = new();
    private TaskCompletionSource<T>? slot;
    private Exception? synchronousError;
    private T synchronousResult = default!;
    private bool completed;

    public bool IsPending => Volatile.Read(ref slot) != null;

    public bool TryStart() => Interlocked.CompareExchange(ref slot, synchronous, null) == null;

    public ValueTask<T> GetResult()
    {
        if (!completed)
        {
            var source = CreateSource();
            Volatile.Write(ref slot, source);
            return new ValueTask<T>(source.Task);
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

    public ValueTask<T> Post(Hub hub, Action run)
    {
        var source = CreateSource();
        if (Interlocked.CompareExchange(ref slot, source, null) != null)
            return new ValueTask<T>(Task.FromException<T>(CreateOverlap()));
        if (
            !hub.TryPost(
                () =>
                {
                    if (Volatile.Read(ref slot) == source)
                        run();
                },
                isAwaited: true
            )
            && Interlocked.CompareExchange(ref slot, null, source) == source
        )
            source.TrySetException(ChannelException.CreateChannelEnd(ErrorCode.ClosedChannel));
        return new ValueTask<T>(source.Task);
    }

    public void Complete(T value)
    {
        if (slot == synchronous)
        {
            synchronousResult = value;
            completed = true;
        }
        else
            Interlocked.Exchange(ref slot, null)?.TrySetResult(value);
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
        var source = Interlocked.Exchange(ref slot, null);
        if (error is OperationCanceledException cancelError)
            source?.TrySetCanceled(cancelError.CancellationToken);
        else
            source?.TrySetException(error);
    }

    public static InvalidOperationException CreateOverlap() =>
        new InvalidOperationException("Await the previous stream operation first.");

    public static TaskCompletionSource<T> CreateSource() =>
        new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
}
