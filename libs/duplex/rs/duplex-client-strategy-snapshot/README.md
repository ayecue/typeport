# duplex-client-strategy-snapshot

After `Ack`, call `sender.register_snapshots(limits)?` once per transport. Bind `Position` on each new [Tracking connection](https://github.com/ayecue/typeport/blob/main/libs/duplex/README.md#delivery):

```rust
use duplex_client_strategy_snapshot::SnapshotExt;
let sender = observer.sender()?;
let positions = sender.bind_snapshot::<Position>(options)?;
positions.submit(&position)?;
positions.flush()?;
```

Only `submit` replaces pending positions. `flush()` makes all pending keys on the channel eligible. Before removing entity 7, call `positions.invalidate(7)?`.
