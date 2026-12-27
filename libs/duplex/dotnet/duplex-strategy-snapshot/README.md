# Typeport.Duplex.Strategy.Snapshot

Use `snapshot by` for independent updates such as entity positions. `SnapshotStrategy` keeps only the latest pending value per key within each binding.

```csharp
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 256, bytes: 128 * 1024, updateBytes: 512);
var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
```

Register once per transport. Both roles share the limits and `snapshots.GetStats()`. Keep `bytes` below 16 MiB and each binding's limits within the transport's limits. Bind outgoing notifications with [ClientSnapshotBinder](https://www.nuget.org/packages/Typeport.Duplex.Client.Strategy.Snapshot) or [ProviderSnapshotBinder](https://www.nuget.org/packages/Typeport.Duplex.Provider.Strategy.Snapshot).

`netstandard2.1` · [Typeport.Duplex.Strategy.Snapshot.Sources](https://www.nuget.org/packages/Typeport.Duplex.Strategy.Snapshot.Sources)
