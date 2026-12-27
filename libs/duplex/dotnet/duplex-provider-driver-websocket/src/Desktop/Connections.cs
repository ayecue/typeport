#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Integration;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Internal.Provider.Driver.WebSocket;

using Typeport.Duplex.Provider.Driver.WebSocket;

/// <summary>Owns each connection from its upgrade, and its transport from the hub's turn that opens it.</summary>
internal sealed class ConnectionPool : IDisposable
{
    private readonly Hub hub;
    private readonly WebSocketListenerOptions options;
    private readonly Action<Transport> configure;
    private readonly object syncRoot = new();
    private readonly HashSet<WebSocketConnection> openQueue = new();

    /// <summary>Only the hub uses these.</summary>
    private readonly HashSet<PreparedTransport> owners = new();
    private int count;
    private bool isStopped;

    public ConnectionPool(Hub hub, WebSocketListenerOptions options, Action<Transport> configure)
    {
        this.hub = hub;
        this.options = options;
        this.configure = configure;
    }

    /// <summary>Each reservation needs a <see cref="Release"/>.</summary>
    public bool TryReserve()
    {
        lock (syncRoot)
        {
            if (isStopped || count == options.MaxConnections)
                return false;
            count++;
            return true;
        }
    }

    public void Release()
    {
        lock (syncRoot)
        {
            count--;
        }
    }

    /// <summary>Opens the connection on the hub, or closes it once the pool has stopped.</summary>
    public void Add(WebSocketConnection connection)
    {
        lock (syncRoot)
        {
            // A stop of the hub can discard the post, and then disposes the queue.
            if (!isStopped && openQueue.Add(connection) && hub.Post(() => Open(connection)))
                return;
            openQueue.Remove(connection);
        }
        connection.Dispose();
    }

    public void Dispose()
    {
        WebSocketConnection[] connections;
        lock (syncRoot)
        {
            if (isStopped)
                return;
            isStopped = true;
            connections = openQueue.ToArray();
            openQueue.Clear();
        }
        foreach (var connection in connections)
            connection.Dispose();
        if (hub.IsCurrent)
            CloseTransports();
        else
            hub.Post(CloseTransports);
    }

    private void Open(WebSocketConnection connection)
    {
        lock (syncRoot)
        {
            if (!openQueue.Remove(connection))
                return;
        }
        PreparedTransport? owner = null;
        try
        {
            owner = WebSocketProvider.Prepare(hub, connection, options.Transport, options.Security);
            owners.Add(owner);
            // Subscribed first, so that a failing subscriber of the application cannot retain the connection.
            owner.Transport.OnShutdown += () => Close(owner);
            configure(owner.Transport);
            if (owners.Contains(owner) && !IsStopped())
                owner.Start();
            else
                Close(owner);
        }
        catch (Exception error)
        {
            // Closing the transport calls the application, whose failure must not replace the first one.
            var failure = new CallbackFailure();
            if (!IsRefusal(error))
                failure.Add(error);
            if (owner != null)
                failure.Invoke(() => Close(owner));
            failure.ThrowOnFailure();
        }
    }

    private void Close(PreparedTransport owner)
    {
        if (owners.Remove(owner))
            owner.Dispose();
    }

    private void CloseTransports()
    {
        List<Exception>? failures = null;
        foreach (var owner in owners.ToArray())
        {
            try
            {
                Close(owner);
            }
            catch (Exception error)
            {
                // Ending a transport calls the application, which must not prevent the others from closing.
                (failures ??= new()).Add(error);
            }
        }
        if (failures != null)
            throw new AggregateException(failures);
    }

    private bool IsStopped()
    {
        lock (syncRoot)
        {
            return isStopped;
        }
    }

    /// <summary>A stop can begin at any time, even while the callback attaches a channel.</summary>
    private bool IsRefusal(Exception error) =>
        error is InvalidOperationException
        && error.InnerException is OperationCanceledException refusal
        && refusal.CancellationToken == hub.StopToken;
}
