# duplex-client-strategy-snapshot

## 1.0.0 · 2026-12-25

### Minor changes

- Submit keyed snapshots from a Duplex client. Import `SnapshotExt`, call `register_snapshots` once per transport, and call `bind_snapshot` for a notification after each connection. The returned `ClientSnapshotBinding` replaces pending values by key and can flush or invalidate them.
