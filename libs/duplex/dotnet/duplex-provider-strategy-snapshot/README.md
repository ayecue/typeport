# Typeport.Duplex.Provider.Strategy.Snapshot

Register `SnapshotStrategy` once per transport. Bind provider snapshots for each accepted connection.

```csharp
using Typeport.Duplex.Provider.Strategy.Snapshot;
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 1024, bytes: 1 << 20, updateBytes: 4096);
transport.RegisterStrategy(new SnapshotStrategy(limits));

var options = new SnapshotOptions(limits, maxAge: 1000, interval: 50);
var binding = ProviderSnapshotBinder.Bind<Status>(tracker, Status.MessageType, options);
binding.Submit(new Status("ready", 7));
```

`Submit` replaces the pending status for that key only on success. `binding.Flush()` makes every binding on the connection ready to send.

`netstandard2.1` · [Typeport.Duplex.Provider.Strategy.Snapshot.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
