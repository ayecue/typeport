# Typeport.Duplex.Provider.Strategy.Snapshot

Typed keyed snapshots that a Typeport Duplex provider sends.

```csharp
var limits = new SnapshotLimits(keys: 1024, bytes: 1 << 20, updateBytes: 4096);
var snapshots = transport.RegisterStrategy(new Snapshots(limits));

var binding = ProviderSnapshots.Bind<Status>(
    tracker,
    Status.MessageType,
    new SnapshotOptions(limits, maxAge: 1000, interval: 50)
);
binding.Offer(new Status("ready", 7));
```

Bind after the connection is accepted, and again for each new connection. An offer replaces the pending value of the
same key. If it fails, the pending value stays and the failed one isn't kept. `Flush` applies to every binding of the
connection.

Register one `Snapshots` per transport, even if it has channels of both roles. Its limits and `GetStats()` cover both;
equal keys of different channels or messages stay separate.

It targets `netstandard2.1`. Of Core it uses only the protocol definitions, never a channel or a transport.

`Typeport.Duplex.Provider.Strategy.Snapshot.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
