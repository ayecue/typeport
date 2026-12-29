# Typeport.Duplex.Provider.Driver.WebSocket

For ASP.NET Core (.NET 10), authenticate requests before upgrade. `OriginPolicy` allows requests without an `Origin` header.

```csharp
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.Provider.Driver.WebSocket;

var policy = new UpgradePolicy("/duplex", OriginPolicy.CreateExact("https://example.org"));
var options = new WebSocketListenerOptions(policy, new WebSocketLimits(), maxConnections: 100);
using var listener = new WebSocketListener(hub, options,
    transport => new CalculatorChannel(transport, calculatorRouter));
app.UseWebSockets();
app.Map("/duplex", listener.HandleAsync);
app.Lifetime.ApplicationStopping.Register(listener.Dispose);
await app.RunAsync();
```

The listener attaches channels on the running hub before reading. It owns the connections. Dispose it when shutdown begins so the host can finish open requests.

On other hosts, check `policy.FindRefusal(path, origin, host)` before accepting. Wrap the socket in a [WebSocketConnection](https://www.nuget.org/packages/Typeport.Duplex.Transport.WebSocket). On the hub thread, call `WebSocketProvider.Prepare(hub, connection)`, attach channels and start the owner. Keep the request open until `connection.Completion`.
