#nullable enable
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class RejectionQueue
{
    private const int MaxDeferredRejections = 16_384;
    private readonly Queue<Rejection> queue = new();
    private Rejection? first;

    public bool HasPending() => first != null;

    public bool CanDefer() => queue.Count < MaxDeferredRejections;

    public bool TryAdd(Rejection rejection)
    {
        // Count the head against the cap only if it cannot be written immediately.
        if (first == null)
            first = rejection;
        else if (CanDefer())
            queue.Enqueue(rejection);
        else
            return false;
        return true;
    }

    public Rejection Dequeue()
    {
        var item = first!.Value;
        first = queue.Count == 0 ? null : queue.Dequeue();
        return item;
    }

    public void Clear()
    {
        first = null;
        queue.Clear();
    }
}
