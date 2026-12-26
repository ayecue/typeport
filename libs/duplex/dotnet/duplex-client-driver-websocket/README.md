# Typeport.Duplex.Client.Driver.WebSocket

Connects duplex client channels of [typeport](https://github.com/ayecue/typeport) to a WebSocket provider in C#.

```csharp
var connection = await WebSocketConnector.ConnectAsync(
    new Uri("wss://example.com/duplex"),
    cancellation: cancellation
);
hub.Post(() =>
{
    var owner = WebSocketConnector.Prepare(hub, connection);
    var channel = new UserChannel(owner.Transport, new UserRouter());
    owner.Start();
});
```

`ConnectAsync` runs on any thread and has no time limit of its own, so pass a cancellation token. `Prepare` and `Start`
run on the hub's thread. Keep the owner and dispose it there to close the connection. If the hub refuses the post,
dispose the connection instead.

`WebSocketClientOptions` sets the limits, and headers, certificates or a proxy through `configure`. The driver doesn't
reconnect: dial again and create new channels.

To permit provider channels on the same connection, call `connection.Prepare` with both attachments. The README of
`Typeport.Duplex.Transport.WebSocket` describes the limits and closing.

It targets `netstandard2.1`. Unity's WebGL player doesn't support `ClientWebSocket`.

`Typeport.Duplex.Client.Driver.WebSocket.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
