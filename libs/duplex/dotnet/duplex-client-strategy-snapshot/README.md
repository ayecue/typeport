# Typeport.Duplex.Client.Strategy.Snapshot

Register `SnapshotStrategy` once per transport. Bind client snapshots after each acknowledgment.

```csharp
using Typeport.Duplex.Client.Strategy.Snapshot;
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(keys: 1024, bytes: 1 << 20, updateBytes: 4096);
transport.RegisterStrategy(new SnapshotStrategy(limits));

var options = new SnapshotOptions(limits, maxAge: 1000, interval: 50);
var binding = ClientSnapshotBinder.Bind<Position>(observer, Position.MessageType, options);
binding.Submit(new Position(7, "moving"));
```

`Submit` replaces the pending position for that key only on success. `binding.Flush()` makes every binding on the connection ready to send.

`netstandard2.1` · [Typeport.Duplex.Client.Strategy.Snapshot.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
