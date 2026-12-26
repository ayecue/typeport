# Typeport.Duplex.Transport.WebSocket

The WebSocket I/O that the client and provider drivers of [typeport](https://github.com/ayecue/typeport) share in C#.
Each binary message carries one duplex batch. Applications normally reference `Typeport.Duplex.Client.Driver.WebSocket`
or `Typeport.Duplex.Provider.Driver.WebSocket`; the types here are in the namespace `Typeport.Duplex.IO.WebSocket`.

## Ownership

`WebSocketConnection` takes ownership of an open `System.Net.WebSockets.WebSocket`. On the hub's thread, `Prepare`
transfers it to a `PreparedTransport`:

```csharp
var owner = connection.Prepare(hub, new[] { WebSocketConnector.Attachment });
var channel = new UserChannel(owner.Transport, new UserRouter());
owner.Start();
```

Nothing is read before `Start`, so attach the channels first. Dispose the owner on the hub's thread to close the
connection. A `WebSocketConnection` that was never prepared must be disposed itself.

A connection permits the roles of the attachments it is prepared with. Pass the client and the provider attachment to
permit both on one connection.

## Behavior

- **Limits:** `WebSocketLimits` bounds an incoming message and an outgoing record, each 16 MiB by default. Exceeding
  either ends the transport with `Overload`. The buffer of a fragmented message grows with the bytes received.
- **Reading:** At most 8 records or 256 KiB wait for the hub, or one larger record. Beyond that, and while the transport
  pauses reads, the peer has to wait. A Close frame behind unread messages is noticed only once they have been read.
- **Writing:** One record is sent at a time and completes once the socket has accepted it. A record is never sent twice.
- **Text messages** are ignored, but count against the limit.
- **Closing:** A Close frame follows the pending record. The socket is aborted if the peer doesn't respond within
  5 seconds. `WebSocketConnection.Completion` completes once the socket is released. Failures abort at once.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries.

`Typeport.Duplex.Transport.WebSocket.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
