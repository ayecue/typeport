# duplex-client-strategy-snapshot

Import `SnapshotExt` for explicit client offers. Register `Snapshots` once per
transport, including when both peers share it. For the tracking protocol:

```rust,ignore
let sender = observer.sender()?;
sender.register_snapshots(limits)?;
let positions = sender.bind_snapshot::<Position>(options)?;
positions.offer(&position)?;
positions.invalidate(7)?;
positions.flush()?;
```

Flush makes all pending offers on this channel eligible. Ordinary `send` stays
ordered. `sender()` needs a connected channel. A later connection needs a new sender and
new bindings.
