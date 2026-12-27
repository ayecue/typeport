# Typeport.Duplex.Client.Strategy.Batch.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- `ClientChannel` installs `ClientBatchPolicy` for ordered and prompt sends. The policy checks negotiated versions and selects messages for re-encoding. An `Overload` rejection leaves no queued copy.
