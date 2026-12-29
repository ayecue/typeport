# duplex-transport

## 1.0.0 · 2026-12-29

### Minor changes

- Use `Transport` and the `Driver` contract independently of channels. The transport handles framing, route registration, scheduling and bounded writes across all routes. Call `Transport.prepare`, attach the initial endpoints to `owner.transport`, then call `owner.start()` to enable input.

- Provide a custom `Scheduler` to `Transport.prepare(driver, { scheduler })` or use the default `RuntimeScheduler`. Use `transport.drain()` with tracked drivers to wait for writes.

- Implement `submit(batch, sequence)` and set `writeCompletion` to `WriteCompletion.Tracked` for tracked writes. Return `Submission.COMPLETE` for synchronous completion. After `Submission.PENDING`, call `receiver.completeWrite?.(sequence)` once or disconnect. Report clean EOF through `receiver.handleEndOfStream?.()`.

- Use `Submission.fail(reason, FailureCategory.Write)` for a failed write and `Submission.fail(reason)` for a refusal. After a pending write fails, call `receiver.handleDisconnect(reason, FailureCategory.Write)`. Enable `reportsSubmissionFailures` only when every write failure is reported.

- Monitoring callbacks receive numeric `FailureCategory` and `HandshakeState` values. Compare them with the exported enum members.

- Synchronous stream segments use private codec buffers and avoid a permit allocation. Frames up to 32 bytes also avoid a temporary view. If a delivery strategy throws, previously accepted frames still flush in order.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.

- Pass a factory through `TransportOptions.orderedStrategy` to choose the ordered strategy for each transport. The default is `BatchStrategy`. The transport owns the frames and enforces ordering and capacity.
