# Typeport.Duplex.Client.Strategy.Snapshot.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Register `SnapshotStrategy` once per transport. Call `ClientSnapshotBinder.Bind` for a keyed client notification on each new connection. Use `Submit` to replace pending values and `Flush` to make them eligible.
