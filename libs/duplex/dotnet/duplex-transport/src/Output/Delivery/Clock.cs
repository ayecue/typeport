#nullable enable
using System;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DeliveryClock
{
    private readonly Hub hub;
    private readonly Action schedule;
    private long deadline = long.MaxValue;
    private IDisposable? timer;
    private DeliveryRegistry? registry;
    private long revision;

    public DeliveryClock(Hub hub, Action schedule)
    {
        this.hub = hub;
        this.schedule = schedule;
    }

    public void Schedule(DeliveryRegistry delivery, long due)
    {
        if (registry == delivery && deadline == due)
            return;
        Cancel();
        if (due == long.MaxValue)
            return;
        registry = delivery;
        deadline = due;
        var registration = revision;
        var next = hub.Schedule(
            due - hub.Now,
            () =>
            {
                if (revision != registration)
                    return;
                deadline = long.MaxValue;
                timer = null;
                var now = hub.Now;
                if (revision == registration)
                {
                    try
                    {
                        delivery.Advance(now);
                    }
                    finally
                    {
                        schedule();
                    }
                }
            }
        );
        if (revision == registration)
            timer = next;
        else
            next.Dispose();
    }

    public void Cancel()
    {
        revision++;
        timer?.Dispose();
        timer = null;
        deadline = long.MaxValue;
        registry = null;
    }
}
