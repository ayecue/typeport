#nullable enable
using System.Threading;
using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex.Integration;

/// <summary>
/// Surrounds each update of a recorder. Until it is disposed, every operation that requires the hub's owner throws, so
/// that a recorder cannot re-enter a transition.
/// </summary>
public readonly ref struct ObservationScope
{
    private readonly HubOwner owner;
    private readonly Thread? thread;

    public ObservationScope(Hub hub)
    {
        owner = hub.Owner;
        thread = owner.Suspend();
    }

    public void Dispose() => owner.Resume(thread);
}
