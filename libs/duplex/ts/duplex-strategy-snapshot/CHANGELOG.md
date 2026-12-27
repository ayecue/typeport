# Changelog

## 1.0.0 · 2026-12-25

### Minor changes

- Register `SnapshotStrategy` on the transport. Use `ClientSnapshotBinder.bind` or `ProviderSnapshotBinder.bind` from the corresponding role’s snapshot package for each connection.

- Pending snapshots share the transport byte budget. Per-binding limits bound the key count, total bytes and update size. A refused replacement preserves the previous value. Expiry runs before a new submission at the same deadline.

- Selection and expiry callbacks can replace a value, invalidate a key or release a binding. The strategy skips removed keys, preserves replacements and accounts for each removal once.
