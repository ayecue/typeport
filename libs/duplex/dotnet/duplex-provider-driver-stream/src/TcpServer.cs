#nullable enable
using System;
using System.Collections.Generic;
using System.Net;
using System.Net.Sockets;
using System.Threading;
using Typeport.Duplex.Integration;
using Typeport.Duplex.IO.Stream;

namespace Typeport.Duplex.Provider.Driver.Stream;

/// <summary>
/// Accepts connections and passes their transports to a callback on the hub, which attaches the channels before the
/// first read. The application owns each accepted driver and disposes it to close the connection;
/// disposing the server only stops further accepts. Stopping the hub disposes the server.
/// </summary>
public sealed class TcpServer : IDisposable
{
    /// <summary>Further clients wait in the listener's backlog while the hub is behind.</summary>
    private const int MaxPendingClients = 16;

    private readonly TcpListener listener;
    private readonly Hub hub;
    private readonly Action<Transport, StreamDriver> accept;
    private readonly ITransportSecurity? security;
    private readonly TransportOptions? options;
    private readonly object syncRoot = new object();
    private readonly Queue<TcpClient> pendingClients = new Queue<TcpClient>();
    private readonly CancellationTokenRegistration stopRegistration;
    private bool isStopped;

    public TcpServer(
        Hub hub,
        IPEndPoint endpoint,
        Action<Transport> accept,
        ITransportSecurity? security = null,
        TransportOptions? options = null
    )
        : this(hub, endpoint, (transport, _) => accept(transport), security, options) { }

    /// <summary>Also passes the driver to the application for write pressure, disposal and abort.</summary>
    public TcpServer(
        Hub hub,
        IPEndPoint endpoint,
        Action<Transport, StreamDriver> accept,
        ITransportSecurity? security = null,
        TransportOptions? options = null
    )
    {
        this.hub = hub;
        this.accept = accept;
        this.security = security;
        this.options = options;
        listener = new TcpListener(endpoint);
        stopRegistration = hub.StopToken.Register(Dispose);
    }

    public IPEndPoint Endpoint => (IPEndPoint)listener.LocalEndpoint;

    /// <summary>Does nothing after <see cref="Dispose"/> or once the hub has begun to stop.</summary>
    public void Start()
    {
        lock (syncRoot)
        {
            if (isStopped)
                return;
            listener.Start();
        }
        new Thread(Accept) { IsBackground = true, Name = "duplex tcp acceptor" }.Start();
    }

    private void Accept()
    {
        while (WaitForClientCapacity())
        {
            TcpClient client;
            try
            {
                client = listener.AcceptTcpClient();
            }
            catch (Exception error)
                when (error is SocketException
                    || error is ObjectDisposedException
                    || error is InvalidOperationException
                )
            {
                return;
            }
            if (!TryAdd(client))
                return;
            if (!hub.Post(OpenNext))
                Dispose();
        }
    }

    private bool WaitForClientCapacity()
    {
        lock (syncRoot)
        {
            while (!isStopped && pendingClients.Count >= MaxPendingClients)
                Monitor.Wait(syncRoot);
            return !isStopped;
        }
    }

    private bool TryAdd(TcpClient client)
    {
        lock (syncRoot)
        {
            if (!isStopped)
            {
                pendingClients.Enqueue(client);
                return true;
            }
        }
        client.Dispose();
        return false;
    }

    private void OpenNext()
    {
        TcpClient client;
        lock (syncRoot)
        {
            if (isStopped)
                return;
            client = pendingClients.Dequeue();
            Monitor.Pulse(syncRoot);
        }
        var connection = Prepare(client);
        if (connection == null)
            return;
        var (owner, driver) = connection.Value;
        if (IsStopping())
        {
            owner.Dispose();
            return;
        }
        try
        {
            accept(owner.Transport, driver);
            // The start also reports an earlier end of the driver, which the transport has yet to observe.
            if (owner.Transport.EndReason == null)
                owner.Start();
        }
        catch (InvalidOperationException error) when (IsRefusal(error))
        {
            owner.Dispose();
        }
        catch (Exception error)
        {
            // Closing the transport calls the application, whose failure must not replace the first one.
            var failure = new CallbackFailure();
            failure.Add(error);
            failure.Invoke(owner.Dispose);
            failure.ThrowOnFailure();
        }
    }

    /// <summary>Closes the client and returns null if it has disconnected or the hub refuses it because of a stop.</summary>
    private (PreparedTransport Owner, StreamDriver Driver)? Prepare(TcpClient client)
    {
        StreamDriver driver;
        try
        {
            driver = ProviderStreamDriver.CreateFromTcpClient(client);
        }
        catch (Exception error)
            when (error is SocketException || error is InvalidOperationException)
        {
            return null;
        }
        try
        {
            return (driver.Prepare(hub, options, security), driver);
        }
        catch (InvalidOperationException error) when (IsRefusal(error))
        {
            return null;
        }
    }

    /// <summary>A stop can begin at any time, even while the callback attaches a channel.</summary>
    private bool IsRefusal(InvalidOperationException error) =>
        error.InnerException is OperationCanceledException refusal
        && refusal.CancellationToken == hub.StopToken;

    /// <summary>The hub cancels its token before the callback that disposes this server has run.</summary>
    private bool IsStopping()
    {
        lock (syncRoot)
        {
            return isStopped || hub.StopToken.IsCancellationRequested;
        }
    }

    /// <summary>Stops accepting. Closes the clients that still wait for the hub without calling back.</summary>
    public void Dispose()
    {
        lock (syncRoot)
        {
            isStopped = true;
            while (pendingClients.Count > 0)
                pendingClients.Dequeue().Dispose();
            Monitor.PulseAll(syncRoot);
        }
        listener.Stop();
        stopRegistration.Dispose();
    }
}
