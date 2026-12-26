#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Integration;

/// <summary>
/// Register and unregister on the owner thread. The hub retains the callback only while registered.
/// It runs after the graceful drain or the final action, before any remaining required posts.
/// </summary>
public sealed class HubShutdownRegistration
{
    private readonly Hub hub;
    private readonly LinkedListNode<Action> node;

    public HubShutdownRegistration(Hub hub, Action close)
    {
        this.hub = hub ?? throw new ArgumentNullException(nameof(hub));
        node = new LinkedListNode<Action>(close ?? throw new ArgumentNullException(nameof(close)));
    }

    /// <summary>True from just before the first shutdown callback, even for an unregistered resource.</summary>
    public bool IsClosed => hub.Lifetimes.IsClosed;

    /// <summary>Returns false once shutdown callbacks have begun. Repeated registration is idempotent.</summary>
    public bool TryRegister()
    {
        hub.VerifyOwner();
        return hub.Lifetimes.TryRegister(node);
    }

    public void Unregister()
    {
        hub.VerifyOwner();
        node.List?.Remove(node);
    }
}
