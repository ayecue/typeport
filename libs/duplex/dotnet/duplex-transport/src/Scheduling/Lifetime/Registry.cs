#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class LifetimeRegistry
{
    private readonly LinkedList<Action> callbacks = new();

    public bool IsClosed { get; private set; }

    public bool TryRegister(LinkedListNode<Action> node)
    {
        if (IsClosed)
            return false;
        if (node.List == null)
            callbacks.AddLast(node);
        return true;
    }

    public bool Close()
    {
        IsClosed = true;
        if (callbacks.Count == 0)
            return false;
        var failure = new CallbackFailure();
        // A callback can unregister itself or another resource.
        while (callbacks.First is LinkedListNode<Action> node)
        {
            callbacks.RemoveFirst();
            failure.Invoke(node.Value);
        }
        failure.ThrowOnFailure();
        return true;
    }
}
