#nullable enable
using System;
using System.Net.WebSockets;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Client.Driver.WebSocket;

public sealed class WebSocketClientOptions
{
    /// <param name="configure">Sets headers, certificates or a proxy before each dial.</param>
    public WebSocketClientOptions(
        WebSocketLimits? limits = null,
        Action<ClientWebSocketOptions>? configure = null
    )
    {
        Limits = limits ?? new WebSocketLimits();
        Configure = configure;
    }

    public WebSocketLimits Limits { get; }

    public Action<ClientWebSocketOptions>? Configure { get; }
}
