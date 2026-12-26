# Typeport.Duplex.Client.Strategy

The messages that a Typeport Duplex client sends, and keyed delivery for one of its connections.

`ClientChannel` implements `IClientSender`. `GetSession()` returns a `ClientSession` for the current connection.
Before acknowledgment or after disconnect, it throws `ChannelException` with `Kind == ChannelExceptionKind.Unavailable`.

This example uses `Typeport.Duplex.Strategy.Snapshot`. Register `Snapshots` once on the transport
and bind `Position` on each new connection:

```csharp
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 1024, bytes: 1 << 20, updateBytes: 4096);
transport.RegisterStrategy(new Snapshots(limits));

var session = observer.GetSession();
session.Bind<Snapshots, SnapshotOptions>(Position.MessageType, new SnapshotOptions(limits, maxAge: 1000));
session.Offer(new Position(7, "moving"));
session.Flush();
```

A `ClientSession` rejects messages that the client doesn't send. It ends with its connection and never reaches a later
one, even if that connection has the same number: `Bind` and `Offer` throw, `Invalidate` returns false and `Flush` has
no effect. Both roles share the registered strategy.

It targets `netstandard2.1`. Of Core it uses only the protocol definitions, never a channel or a transport.

`Typeport.Duplex.Client.Strategy.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
