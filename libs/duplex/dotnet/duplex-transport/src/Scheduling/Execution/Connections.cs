#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Internal.Scheduler;

// An idle transport must remain collectable even while its hub is running.
internal sealed class ConnectionTracker
{
    private readonly List<WeakReference<Transport>> connections = new();
    private int nextCollection = 64;

    public void Register(Transport transport)
    {
        if (connections.Count >= nextCollection)
        {
            connections.RemoveAll(connection =>
                !connection.TryGetTarget(out var target) || target.EndReason != null
            );
            nextCollection = Math.Max(64, connections.Count * 2);
        }
        connections.Add(new WeakReference<Transport>(transport));
    }

    public void Abort()
    {
        var failure = new CallbackFailure();
        foreach (var connection in connections)
            if (connection.TryGetTarget(out var transport))
                failure.Invoke(transport.Abort);
        connections.Clear();
        failure.ThrowOnFailure();
    }
}
