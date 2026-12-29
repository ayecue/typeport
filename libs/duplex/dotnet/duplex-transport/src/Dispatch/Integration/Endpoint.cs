#nullable enable
using System;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Integration;

/// <summary>Schedules work on the hub owner for the lifetime of one route registration.</summary>
public sealed class EndpointDispatch
{
    private readonly Hub hub;
    private FragmentOrder? order;

    internal EndpointDispatch(Hub hub, FragmentOrder order)
    {
        this.hub = hub;
        this.order = order;
    }

    internal bool IsRevoked => order == null;

    public FragmentMark? Reserve()
    {
        hub.VerifyOwner();
        return order?.Reserve(this);
    }

    public void Release(FragmentMark mark)
    {
        hub.VerifyOwner();
        order?.Release(mark, this);
    }

    /// <summary>Read the frame body only during dispatch. Transport can compact it while queued.</summary>
    public void Enqueue(Action task, Frame? frame = null, PooledBuffer? lease = null)
    {
        hub.VerifyOwner();
        if (order == null)
            return;
        order.Add(
            new DispatchEntry(
                task ?? throw new ArgumentNullException(nameof(task)),
                frame,
                owner: this,
                lease: lease
            )
        );
    }

    /// <summary>
    /// An incomplete notification may fill its reserved position once. A foreign, filled or expired
    /// mark places the work at the end of the queue. Transport owns the frame body until dispatch.
    /// </summary>
    public void Enqueue(
        IDispatchWork work,
        Frame frame,
        FragmentMark? mark = null,
        PooledBuffer? lease = null
    )
    {
        hub.VerifyOwner();
        if (order == null)
            return;
        order.Add(
            new DispatchEntry(
                null,
                frame,
                work ?? throw new ArgumentNullException(nameof(work)),
                this,
                lease: lease
            ),
            mark
        );
    }

    public void ResumeDispatch()
    {
        hub.VerifyOwner();
        order?.ResumeDispatch(this);
    }

    internal void Revoke()
    {
        hub.VerifyOwner();
        var current = order;
        order = null;
        current?.Revoke(this);
    }
}
