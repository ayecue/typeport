#nullable enable
using System;
using System.Net;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Http;
using Typeport.Duplex.Internal.Provider.Driver.WebSocket;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Provider.Driver.WebSocket;

/// <summary>
/// Upgrades ASP.NET Core requests and owns their transports. Each ends with its last channel, its peer or the listener.
/// Stopping the hub disposes the listener.
/// </summary>
public sealed class WebSocketListener : IDisposable
{
    private readonly Hub hub;
    private readonly WebSocketListenerOptions options;
    private readonly ConnectionPool connections;
    private readonly CancellationTokenRegistration stopRegistration;

    /// <param name="configure">
    /// Attaches the channels of each connection on the hub, before any input. If it throws, only that connection closes
    /// and the hub reports the failure.
    /// </param>
    public WebSocketListener(Hub hub, WebSocketListenerOptions options, Action<Transport> configure)
    {
        this.hub = hub ?? throw new ArgumentNullException(nameof(hub));
        this.options = options ?? throw new ArgumentNullException(nameof(options));
        connections = new ConnectionPool(
            hub,
            options,
            configure ?? throw new ArgumentNullException(nameof(configure))
        );
        stopRegistration = hub.StopToken.Register(Dispose);
    }

    /// <summary>
    /// Handles one request until its connection has closed. Map it as an endpoint after <c>UseWebSockets</c>. The host
    /// authenticates the request before this call.
    /// </summary>
    public async Task HandleAsync(HttpContext context)
    {
        var refusal = UpgradeRequest.FindRefusal(context, options.Policy);
        if (refusal == null && !connections.TryReserve())
            refusal = HttpStatusCode.ServiceUnavailable;
        if (refusal != null)
        {
            context.Response.StatusCode = (int)refusal;
            return;
        }
        try
        {
            var socket = await context.WebSockets.AcceptWebSocketAsync().ConfigureAwait(false);
            var connection = new WebSocketConnection(socket, options.Limits);
            connections.Add(connection);
            await connection.Completion.ConfigureAwait(false);
        }
        finally
        {
            connections.Release();
        }
    }

    /// <summary>
    /// Refuses further requests and closes the open connections, from any thread. On the hub's owner their transports
    /// have ended when this returns. Dispose it when the host begins to stop, because the host waits for open requests.
    /// </summary>
    public void Dispose()
    {
        stopRegistration.Dispose();
        connections.Dispose();
    }
}
