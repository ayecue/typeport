#nullable enable
using System;

namespace Typeport.Duplex.Integration;

public static class HubScheduler
{
    /// <summary>
    /// Refuses new operations from the start of a stop. If the caller awaits the result,
    /// <see cref="Hub.StopAsync"/> runs the operation after shutdown callbacks instead of discarding it.
    /// </summary>
    public static bool TryPost(this Hub hub, Action operation, bool isAwaited = false) =>
        hub.TryPost(operation, isAwaited);

    /// <summary>Queues cleanup even during a stop. A successful post survives <see cref="Hub.StopAsync"/>.</summary>
    public static bool PostCleanup(this Hub hub, Action task) => hub.PostCleanup(task);

    /// <summary>Throws if the calling thread does not own the hub.</summary>
    public static void VerifyOwner(this Hub hub) => hub.VerifyOwner();

    /// <summary>True once <see cref="Hub.Start"/> has transferred ownership to a dedicated thread.</summary>
    public static bool IsDedicated(this Hub hub) => hub.Owner.IsDedicated;

    /// <summary>Identifies a refused startup by the <see cref="Hub.StopToken"/> on the inner exception.</summary>
    public static InvalidOperationException CreateRefusal(this Hub hub) => hub.CreateRefusal();
}
