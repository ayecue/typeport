# Typeport.Duplex.Provider.Strategy

The messages that a Typeport Duplex provider sends, and keyed delivery for one of its connections.

`ProviderChannel` implements `IProviderSender`. `GetSession()` returns a `ProviderSession` for the current connection.
While waiting for a connection or after disconnect, it throws `ChannelException` with `Kind == ChannelExceptionKind.Unavailable`.

This example uses `Typeport.Duplex.Strategy.Snapshot`. Register `Snapshots` once on the transport
and bind `Status` on each new connection:

```csharp
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 1024, bytes: 1 << 20, updateBytes: 4096);
transport.RegisterStrategy(new Snapshots(limits));

var session = tracker.GetSession();
session.Bind<Snapshots, SnapshotOptions>(Status.MessageType, new SnapshotOptions(limits, maxAge: 1000));
session.Offer(new Status("ready", 7));
session.Flush();
```

A `ProviderSession` rejects messages that the provider doesn't send. It ends with its connection and never reaches a
later one, even if that connection has the same number: `Bind` and `Offer` throw, `Invalidate` returns false and `Flush`
has no effect. Both roles share the registered strategy.

It targets `netstandard2.1`. Of Core it uses only the protocol definitions, never a channel or a transport.

`Typeport.Duplex.Provider.Strategy.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
