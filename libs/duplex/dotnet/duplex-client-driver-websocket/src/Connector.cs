#nullable enable
using System;
using System.Net.WebSockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Client.Driver.WebSocket;

public static class WebSocketConnector
{
    /// <summary>Permits client channels.</summary>
    public static WebSocketAttachment Attachment { get; } = new(DriverRoles.Client);

    /// <summary>
    /// Dials from any thread, without a time limit of its own. A failure or cancellation releases the socket. Continue
    /// on the hub with <see cref="Prepare"/>, or dispose the connection.
    /// </summary>
    public static Task<WebSocketConnection> ConnectAsync(
        Uri destination,
        WebSocketClientOptions? options = null,
        CancellationToken cancellation = default
    )
    {
        VerifyDestination(destination);
        return DialAsync(destination, options ?? new WebSocketClientOptions(), cancellation);
    }

    /// <summary>
    /// Permits only client channels. For both roles call <see cref="WebSocketConnection.Prepare"/>, which describes the
    /// ownership.
    /// </summary>
    public static PreparedTransport Prepare(
        Hub hub,
        WebSocketConnection connection,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    ) => connection.Prepare(hub, new[] { Attachment }, options, security);

    private static void VerifyDestination(Uri destination)
    {
        if (destination == null)
            throw new ArgumentNullException(nameof(destination));
        if (
            !destination.IsAbsoluteUri
            || (destination.Scheme != "ws" && destination.Scheme != "wss")
            || destination.UserInfo.Length > 0
            || destination.Fragment.Length > 0
        )
            throw new ArgumentException(
                "expected a ws or wss URI without credentials or fragment",
                nameof(destination)
            );
    }

    private static async Task<WebSocketConnection> DialAsync(
        Uri destination,
        WebSocketClientOptions options,
        CancellationToken cancellation
    )
    {
        cancellation.ThrowIfCancellationRequested();
        var socket = new ClientWebSocket();
        try
        {
            options.Configure?.Invoke(socket.Options);
            await socket.ConnectAsync(destination, cancellation).ConfigureAwait(false);
            cancellation.ThrowIfCancellationRequested();
            return new WebSocketConnection(socket, options.Limits);
        }
        catch (Exception error)
        {
            socket.Dispose();
            // Some runtimes report an aborted socket instead.
            if (cancellation.IsCancellationRequested && !(error is OperationCanceledException))
                throw new OperationCanceledException("the dial was canceled", error, cancellation);
            throw;
        }
    }
}
