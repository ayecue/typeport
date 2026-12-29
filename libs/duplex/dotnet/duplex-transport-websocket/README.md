# Typeport.Duplex.Transport.WebSocket

`Typeport.Duplex.IO.WebSocket.WebSocketConnection` takes exclusive ownership of an open socket. To allow both roles, prepare it on the hub thread:

```csharp
var connection = new WebSocketConnection(socket);
var roles = new[] { WebSocketConnector.Attachment, WebSocketProvider.Attachment };
var owner = connection.Prepare(hub, roles);
// Attach channels to owner.Transport before starting reads.
owner.Transport.OnShutdown += owner.Dispose;
owner.Start();
```

Each binary message carries one batch. `WebSocketLimits` defaults to 16 MiB per message in either direction. Oversize messages cause `Overload`, including ignored text. Reads pause at 8 records or 256 KiB pending, allowing one larger record alone.

Dispose unused connections directly. After preparation, dispose the owner on the hub. The pending send and close handshake share a five-second timeout. Await `connection.Completion` for socket release.
