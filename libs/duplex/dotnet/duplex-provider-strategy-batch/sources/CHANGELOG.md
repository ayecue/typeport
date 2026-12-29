# Typeport.Duplex.Provider.Strategy.Batch.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- `ProviderChannel` installs `ProviderBatchPolicy` for ordered and prompt sends. The policy checks negotiated versions and selects messages for re-encoding. An `Overload` rejection leaves no queued copy.
