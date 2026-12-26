#nullable enable
namespace Typeport.Duplex.Internal.Network;

/// <summary>Each registration is also its queue node so cancellation can unlink it in constant time.</summary>
internal sealed class CapacityQueue
{
    private CapacityWait? last;

    public CapacityWait? First { get; private set; }

    public long Registrations { get; private set; }

    private bool Contains(CapacityWait wait) => wait.Previous != null || First == wait;

    public bool HasWaitingEndpoint(CapacityWait? except = null)
    {
        var registrations = Registrations;
        var wait = First;
        while (wait != null)
        {
            var next = wait.Next;
            var needed = wait != except && wait.NeedsCapacity?.Invoke() == true;
            // A callback can cancel itself or a sibling. A new registration invalidates
            // this scan; following a repeatedly re-registered node could loop forever.
            if (registrations != Registrations)
                return First != null;
            if (needed && Contains(wait))
                return true;
            wait =
                next == null || Contains(next) ? next
                : Contains(wait) ? wait.Next
                : First;
        }
        return false;
    }

    public void Prioritize(CapacityWait wait)
    {
        if (First == wait || !Remove(wait))
            return;
        wait.Next = First;
        First!.Previous = wait;
        First = wait;
    }

    public bool Add(CapacityWait wait)
    {
        if (Contains(wait))
            return false;
        Registrations++;
        wait.Previous = last;
        if (last == null)
            First = wait;
        else
            last.Next = wait;
        last = wait;
        return true;
    }

    public bool Remove(CapacityWait wait)
    {
        if (wait.Previous != null)
            wait.Previous.Next = wait.Next;
        else if (First == wait)
            First = wait.Next;
        else
            return false;

        if (wait.Next != null)
            wait.Next.Previous = wait.Previous;
        else
            last = wait.Previous;
        wait.Next = wait.Previous = null;
        return true;
    }

    public void Clear()
    {
        while (First != null)
            Remove(First);
    }
}
