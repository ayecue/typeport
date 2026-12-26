#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class CapacityRetry
{
    private Action? task;
    private ActiveSession? session;
    private long revision;

    private readonly EndpointRoute route;

    public CapacityRetry(EndpointRoute route)
    {
        this.route = route;
        route.SetCapacityHandler(Resume, NeedsCapacity);
    }

    public bool IsScheduled() => task != null || session != null;

    // A terminal response can withdraw the final credit, cancellation or write before the wakeup.
    private bool NeedsCapacity() =>
        task != null
        || (
            session?.Exchanges is { IsWritable: true } store
            && (store.Sender.HasEarlierOutput || store.Writes.HasPending)
        );

    public void Schedule(ActiveSession session) => Schedule(null, session);

    public void Schedule(Action task) => Schedule(task, null);

    /// <summary>Waits with the transport's other writers for capacity.</summary>
    private void Schedule(Action? task, ActiveSession? session)
    {
        if (IsScheduled())
            return;
        this.task = task;
        this.session = session;
        var registration = ++revision;
        try
        {
            route.ScheduleCapacityCheck();
        }
        catch
        {
            // Registration can reenter and schedule the same node for a new session.
            if (registration == revision)
                Cancel();
            throw;
        }
    }

    private void Resume()
    {
        var resume = task;
        var active = session;
        task = null;
        session = null;
        try
        {
            if (active != null)
                active.Exchanges.Sender.DrainQueue(active.Exchanges.Lifecycle, active);
            else
                resume!();
        }
        catch (ChannelException)
        {
            // A send from an `OnAck` handler can exceed the limit again, which must not terminate the hub.
        }
    }

    public void Cancel()
    {
        if (!IsScheduled())
            return;
        revision++;
        task = null;
        session = null;
        route.CancelCapacityCheck();
    }
}
