# Typeport.Duplex.Client.Driver.WebSocket

Set a deadline with a cancellation token. `ConnectAsync` has no built-in timeout. Use `WebSocketClientOptions` to configure headers, certificates, proxy or size limits.

```csharp
using Typeport.Duplex.Client.Driver.WebSocket;

var connection = await WebSocketConnector.ConnectAsync(
    new Uri("wss://example.org/duplex"), cancellation: cancellation);
var posted = hub.Post(() =>
{
    var owner = WebSocketConnector.Prepare(hub, connection);
    try
    {
        var user = new UserChannel(owner.Transport, new UserRouter());
        owner.Transport.OnShutdown += owner.Dispose;
        owner.Start();
    }
    catch { owner.Dispose(); throw; }
});
if (!posted) connection.Dispose();
```

The hub thread owns the prepared [connection](https://www.nuget.org/packages/Typeport.Duplex.Transport.WebSocket). Close the channels to trigger shutdown. To reconnect, open a new socket and recreate the channels.
