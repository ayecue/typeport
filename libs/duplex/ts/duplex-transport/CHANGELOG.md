# duplex-transport

## 1.0.1 · 2026-12-30

### Patch changes

- Report `VersionMismatch` when a client and provider run different Duplex core majors, such as 0.6 and 1.0, instead of retrying until `Timeout`. Providers refuse core 1 clients, and clients close when a provider of another core major listens. Secure transports report `VersionMismatch` instead of `Insecure`. The client's version refusal identifies the peer to update.
- typeport-cli, duplex-cs, duplex-protocol, duplex-ts, typeport-generator-core, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary-layout-cs, typecast-json-cs, typedef-cs, typedef-rs, typedef-schema, typedef-ts: Fix generated protocol migrations that move fields into or out of a flattened struct. Rust migrations with text or lists didn't compile, and TypeScript and C# migrations left out the flattened fields. Rust migrations no longer trigger the Clippy lints `needless_question_mark`, `redundant_field_names` and `ptr_arg`.

  A `manual field` rule on a flattened struct now works in every language. Rust migrations ignored the result of the method you implement, and TypeScript and C# migrations had no method. If your schema has such a rule, its TypeScript or C# migration has a new abstract method to implement.

  C# migrations that convert several optional or nullable fields of one message, struct or variant now compile.

  C# code for a field filled with `map` from a `bool` now compiles, in migrations and in the JSON and binary codecs.

  `typeport generate` now reports a protocol version of encoding revision 0 as an error instead of panicking.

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
