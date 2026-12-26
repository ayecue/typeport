# Typeport.Duplex.Provider.Driver.WebSocket

Serves duplex provider channels of [typeport](https://github.com/ayecue/typeport) over WebSockets in C#.

## ASP.NET Core

The `net10.0` build includes `WebSocketListener`:

```csharp
var listener = new WebSocketListener(
    hub,
    new WebSocketListenerOptions(
        new UpgradePolicy("/duplex", OriginPolicy.CreateExact("https://example.com")),
        new WebSocketLimits(),
        maxConnections: 100
    ),
    transport => new CalculatorChannel(transport, new Calculator())
);
application.UseWebSockets();
application.Map("/duplex", listener.HandleAsync);
application.Lifetime.ApplicationStopping.Register(listener.Dispose);
```

The callback attaches the channels on the hub's thread, before any input. The listener owns the transports: each closes
with its last channel, its peer, the listener or the hub. Dispose the listener when the host begins to stop, because the
host waits for open connections.

| Refusal | Status |
|---|---|
| Another path | 404 |
| Another origin | 403 |
| No WebSocket upgrade | 426 |
| `maxConnections` reached, or the listener is disposed | 503 |

An origin policy only restricts browsers: requests without an `Origin` header always pass. Authenticate requests with
the host's middleware or with `ITransportSecurity`.

## Other hosts

The `netstandard2.1` build has no listener. Check each request with `UpgradePolicy.FindRefusal`, accept it with your
host, and pass the socket to `new WebSocketConnection(socket, limits)`. Then prepare it on the hub's thread with
`WebSocketProvider.Prepare`, attach the channels and call `Start`. The request must stay open until
`WebSocketConnection.Completion`.

To permit client channels on the same connection, call `connection.Prepare` with both attachments. The README of
`Typeport.Duplex.Transport.WebSocket` describes the ownership, limits and closing.

`Typeport.Duplex.Provider.Driver.WebSocket.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
