# Changelog

## 1.0.0 · 2026-12-29

### Minor changes

- `SnapshotStrategy` retains the latest pending notification per key. Import `SnapshotExt` from `duplex-client-strategy-snapshot` or `duplex-provider-strategy-snapshot` to register and bind it.

- Pending snapshots share the transport byte budget. Per-binding limits bound the key count, total bytes and update size. A refused replacement preserves the previous value. Expiry runs before a new submission at the same deadline.

- When ordered traffic limits selection to one frame, the strategy maintains a deadline index to avoid scanning every pending key.
