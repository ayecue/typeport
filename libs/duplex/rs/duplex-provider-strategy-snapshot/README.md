# duplex-provider-strategy-snapshot

Import `SnapshotExt` for explicit provider offers. Register `Snapshots` once per
transport, including when both peers share it. For the tracking protocol:

```rust,ignore
let sender = tracker.sender()?;
sender.register_snapshots(limits)?;
let statuses = sender.bind_snapshot::<Status>(options)?;
statuses.offer(&status)?;
statuses.invalidate(7)?;
statuses.flush()?;
```

Flush makes all pending offers on this channel eligible. Ordinary `send` stays
ordered. `sender()` needs a connected channel. A later connection needs a new sender and
new bindings.
