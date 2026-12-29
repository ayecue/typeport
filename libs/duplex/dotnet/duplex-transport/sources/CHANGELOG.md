# Typeport.Duplex.Transport.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Prepare with `Transport.Prepare(hub, driver)`, attach channels to `owner.Transport`, then call `owner.Start()` on the hub thread. Choose the client or provider driver for HTTP, streams, WebSockets or workers.

- Implement `IDriver.Start` and `IDriver.Submit(record, sequence)`. Return `Submission.Complete` for synchronous completion. After `Submission.Pending`, call `IDriverReceiver.CompleteWrite(sequence)` once or disconnect. At clean EOF call `IDriverReceiver.PostEndOfStream()` so earlier deliveries can finish.

- Use `IReadControl` to pause reads and `IWriteNotification` to signal capacity. `IStreamWindow` supplies a default receive window. Implement `IFailureReports` only if every failed write is reported through `Submit` or a disconnect with `FailureCategory.Write`.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.

- Pass a factory through `new TransportOptions(orderedStrategy: factory)` to choose the ordered strategy for each transport. The default is `BatchStrategy`. The transport owns the frames and enforces ordering and capacity.
