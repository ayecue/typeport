# duplex-provider-strategy-snapshot

Call `sender.register_snapshots(limits)?` once per transport, even when both roles share it. Bind [snapshots](https://github.com/ayecue/typeport/blob/main/libs/duplex/README.md#delivery) for each active, unmigrated session:

```rust
use duplex_provider_strategy_snapshot::SnapshotExt;
let sender = tracker.sender()?;
let statuses = sender.bind_snapshot::<Status>(options)?;
statuses.submit(&status)?;
statuses.flush()?;
```

`statuses.invalidate(7)?` removes a pending update for entity 7. `flush()` covers every binding on the channel.
