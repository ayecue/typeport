#nullable enable
using System;
using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex.Integration;

/// <summary>
/// Restricts readers to the hub's thread while the observed object can still record. References it weakly, so a reader
/// cannot retain it.
/// </summary>
public sealed class OwnerAccess
{
    private readonly WeakReference target;
    private readonly HubOwner owner;
    private volatile bool isFinished;

    internal OwnerAccess(object target, Hub hub)
    {
        this.target = new WeakReference(target);
        owner = hub.Owner;
    }

    /// <summary>False once the observed object was collected.</summary>
    public bool IsAlive => target.IsAlive;

    internal object? Target => target.Target;

    /// <summary>Distinguishes hubs even when one thread pumps several of them.</summary>
    public bool BelongsTo(Hub hub) => owner == hub.Owner;

    /// <summary>
    /// Throws an <see cref="InvalidOperationException"/> on another thread, unless the object has finished or was
    /// collected.
    /// </summary>
    public void Verify()
    {
        if (!isFinished && target.IsAlive)
            owner.Verify();
    }

    /// <summary>Publishes the final values to every thread.</summary>
    internal void Finish() => isFinished = true;
}
