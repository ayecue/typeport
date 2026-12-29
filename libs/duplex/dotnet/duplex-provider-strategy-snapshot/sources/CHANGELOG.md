# Typeport.Duplex.Provider.Strategy.Snapshot.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Register `SnapshotStrategy` once per transport. Call `ProviderSnapshotBinder.Bind` for a keyed provider notification on each new connection. Use `Submit` to replace pending values and `Flush` to make them eligible.
