#nullable enable
using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ItemReader<T, E> : IStreamReader<T, E>
{
    private readonly Hub hub;
    private readonly object gate = new();
    private readonly Queue<T> items = new();
    private readonly Operation<StreamItem<T>> read = new();
    private readonly TaskCompletionSource<E> result;
    private readonly Action runBeginRead;
    private readonly Action runConsume;
    private int pendingConsume;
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
        runBeginRead = BeginRead;
        runConsume = FlushWindowConsumption;
    }

    public ReceiveWindow Window { get; }
    public Task<E> Result => result.Task;
    public bool HasEnded
    {
        get
        {
            lock (gate)
                return ended;
        }
    }

    public ValueTask<StreamItem<T>> ReadAsync()
    {
        var isCurrent = hub.IsCurrent;
        var hasItem = false;
        var postConsume = false;
        T item = default!;

        // Active-stream fast path: dequeue already-buffered items without a hub round-trip.
        // Ended streams still go through hub posting so shutdown ordering stays exact.
        lock (gate)
        {
            if (!reading && !read.IsPending && !ended && items.Count > 0)
            {
                item = items.Dequeue();
                hasItem = true;
                if (!isCurrent)
                {
                    pendingConsume++;
                    postConsume = pendingConsume == 1;
                }
            }
        }

        if (hasItem)
        {
            if (isCurrent)
                Window.Consume();
            else if (postConsume)
                hub.Post(runConsume);
            return new ValueTask<StreamItem<T>>(new StreamItem<T>(item));
        }

        if (!isCurrent)
            return read.Post(hub, runBeginRead);
        if (!read.TryStart())
            return new ValueTask<StreamItem<T>>(
                Task.FromException<StreamItem<T>>(Operation<T>.CreateOverlap())
            );
        BeginRead();
        return read.GetResult(hub);
    }

    private void FlushWindowConsumption()
    {
        int count;
        lock (gate)
        {
            count = pendingConsume;
            pendingConsume = 0;
        }
        for (var index = 0; index < count; index++)
            Window.Consume();
    }

    private void BeginRead()
    {
        lock (gate)
            reading = true;
        Deliver();
    }

    private void Deliver()
    {
        var hasItem = false;
        var hasEnd = false;
        T item = default!;
        Exception? error = null;
        lock (gate)
        {
            if (!reading || (items.Count == 0 && !ended))
                return;
            reading = false;
            if (items.Count > 0)
            {
                item = items.Dequeue();
                hasItem = true;
            }
            else
            {
                hasEnd = true;
                error = failure;
            }
        }
        if (hasItem)
        {
            read.Complete(new StreamItem<T>(item));
            Window.Consume();
        }
        else if (hasEnd)
        {
            if (error != null)
                read.Fail(error);
            else
                read.Complete(default);
        }
    }

    public void Push(T item)
    {
        lock (gate)
        {
            if (ended)
                return;
            items.Enqueue(item);
        }
        Deliver();
    }

    public void PushRange(T[] batch, int count)
    {
        if (count <= 0)
            return;
        lock (gate)
        {
            if (ended)
                return;
            for (var index = 0; index < count; index++)
                items.Enqueue(batch[index]);
        }
        Deliver();
    }

    public void Finish(E end)
    {
        lock (gate)
        {
            if (ended)
                return;
            ended = true;
        }
        Window.Close();
        Deliver();
        result.TrySetResult(end);
    }

    public void Fail(Exception error)
    {
        lock (gate)
        {
            if (ended)
                return;
            ended = true;
            failure = error;
            // Local cancellation abandons input. A peer error follows items already delivered to this stream.
            if (error is OperationCanceledException)
                items.Clear();
        }
        Window.Close();
        Deliver();
        if (error is OperationCanceledException cancelError)
            result.TrySetCanceled(cancelError.CancellationToken);
        else
            result.TrySetException(error);
    }
}
