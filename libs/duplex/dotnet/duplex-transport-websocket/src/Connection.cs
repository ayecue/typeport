#nullable enable
using System;
using System.Collections.Generic;
using System.Net.WebSockets;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Internal.IO.WebSocket;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.IO.WebSocket;

/// <summary>Owns a connected socket until <see cref="Prepare"/> transfers it to one transport.</summary>
public sealed class WebSocketConnection : IDisposable
{
    private static readonly ConditionalWeakTable<Socket, object> adoptedSockets = new();

    private readonly Socket socket;
    private readonly SocketCloser closer;
    private int isTransferred;

    /// <summary>
    /// Takes ownership of an open socket that nothing else reads or writes. The caller remains the owner if this throws. The host
    /// must have validated the path and origin of an accepted socket.
    /// </summary>
    public WebSocketConnection(Socket socket, WebSocketLimits? limits = null)
    {
        if (socket == null)
            throw new ArgumentNullException(nameof(socket));
        if (socket.State != WebSocketState.Open)
            throw new ArgumentException("expected an open WebSocket", nameof(socket));
        try
        {
            adoptedSockets.Add(socket, adoptedSockets);
        }
        catch (ArgumentException)
        {
            throw new InvalidOperationException("the WebSocket already belongs to a connection");
        }
        this.socket = socket;
        Limits = limits ?? new WebSocketLimits();
        closer = new SocketCloser(socket);
    }

    public WebSocketLimits Limits { get; }

    /// <summary>
    /// Completes without an error once the socket is released, after any closing handshake. A host must not end an
    /// accepted request before that.
    /// </summary>
    public Task Completion => closer.Completion;

    /// <summary>
    /// Requires the hub's owner. The returned owner reads nothing before its start and releases the socket on disposal.
    /// After invalid arguments the caller still owns the connection. A later failure closes it.
    /// </summary>
    public PreparedTransport Prepare(
        Hub hub,
        IEnumerable<WebSocketAttachment> attachments,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    )
    {
        if (hub == null)
            throw new ArgumentNullException(nameof(hub));
        var roles = WebSocketAttachment.CombineRoles(attachments);
        if (!hub.IsCurrent)
            throw new InvalidOperationException("prepare the connection on the hub's thread");
        if (!TryTransfer())
            throw new InvalidOperationException("the connection was already prepared or disposed");
        var driver = new WebSocketDriver(socket, Limits, roles, closer);
        try
        {
            return Transport.Prepare(hub, driver, options, security);
        }
        catch
        {
            driver.Dispose();
            throw;
        }
    }

    /// <summary>Closes an unused socket, from any thread. Has no effect after <see cref="Prepare"/>.</summary>
    public void Dispose()
    {
        if (TryTransfer())
            closer.Close(Task.CompletedTask, Task.CompletedTask);
    }

    private bool TryTransfer() => Interlocked.Exchange(ref isTransferred, 1) == 0;
}
