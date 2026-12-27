#nullable enable
using System;
using System.Collections.Generic;
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ItemReader<T, E> : IStreamReader<T, E>
{
    private readonly Hub hub;
    private readonly Queue<T> items = new();
    private readonly Operation<StreamItem<T>> read = new();
    private readonly TaskCompletionSource<E> result;
    private bool reading;
    private bool ended;
    private Exception? failure;

    public ItemReader(
        ExchangeEntry entry,
        StreamType stream,
        TaskCompletionSource<E>? result = null
    )
    {
        hub = entry.Store.Hub;
        Window = new ReceiveWindow(entry, stream, result != null);
        this.result = result ?? Operation<E>.CreateSource();
    }

    public ReceiveWindow Window { get; }
    public Task<E> Result => result.Task;
    public bool HasEnded => ended;

    public ValueTask<StreamItem<T>> ReadAsync()
    {
        if (!hub.IsCurrent)
            return read.Post(hub, BeginRead);
        if (!read.TryStart())
            return new ValueTask<StreamItem<T>>(
                Task.FromException<StreamItem<T>>(Operation<T>.CreateOverlap())
            );
        BeginRead();
        return read.GetResult();
    }

    private void BeginRead()
    {
        reading = true;
        Deliver();
    }

    private void Deliver()
    {
        if (!reading)
            return;
        if (items.Count == 0 && !ended)
            return;
        reading = false;
        if (items.Count > 0)
        {
            var item = items.Dequeue();
            read.Complete(new StreamItem<T>(item));
            Window.Consume();
        }
        else if (failure != null)
            read.Fail(failure);
        else
            read.Complete(default);
    }

    public void Push(T item)
    {
        if (ended)
            return;
        items.Enqueue(item);
        Deliver();
    }

    public void Finish(E end)
    {
        if (ended)
            return;
        ended = true;
        Window.Close();
        Deliver();
        result.TrySetResult(end);
    }

    public void Fail(Exception error)
    {
        if (ended)
            return;
        ended = true;
        Window.Close();
        failure = error;
        // Local cancellation abandons input. A peer error follows items already delivered to this stream.
        if (error is OperationCanceledException)
            items.Clear();
        Deliver();
        if (error is OperationCanceledException cancelError)
            result.TrySetCanceled(cancelError.CancellationToken);
        else
            result.TrySetException(error);
    }
}
