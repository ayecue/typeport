# Typeport.Duplex.Strategy.Snapshot

Keyed snapshots for duplex transports in C#: a newer value replaces the pending one of the same key. Use them only for
independent updates of a notification declared `snapshot by`, such as the position of an entity.

```csharp
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 256, bytes: 128 * 1024, updateBytes: 512);
var snapshots = transport.RegisterStrategy(new Snapshots(limits));
```

Register one instance per transport. `Typeport.Duplex.Client.Strategy.Snapshot` and
`Typeport.Duplex.Provider.Strategy.Snapshot` add typed offers for each role. `GetStats()` counts pending, replaced,
expired, invalidated and committed values. A `DeliveryPolicy` changes when values are sent.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Strategy.Snapshot.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
