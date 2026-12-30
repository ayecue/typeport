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

- Run Duplex transports without the channel runtime. The crate provides `Transport`, the `Driver` contract, framing, dispatch, bounded output and, with the `security` feature, Noise encryption.

  `Transport::prepare` returns a `PreparedTransport`. Register endpoints on its `transport()`, then call `start` to enable input. Dropping it before `start` ends the transport and its channels with `ClosedChannel`.

  Drivers accept one record at a time through `submit(batch, sequence)` and return `Submission::Failure(ErrorCode::Overload)` for a record they cannot accept. `Transport::drain` waits until a tracked driver has completed all writes.

- Custom drivers declare `Driver::COMPLETION` and install input in `Driver::start`. After `Submission::Pending`, call `WeakTransport::complete_write(sequence)` once or disconnect. At clean EOF call `WeakTransport::handle_end_of_stream()` so earlier deliveries can finish before `Driver::handle_end`.

- Set `REPORTS_WRITE_FAILURES` only if the driver reports failed writes through `WeakTransport::fail_write(sequence, FailureCategory::Write)`. A panic in `submit` ends the transport before unwinding resumes. The record is never retried.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.

- Pass a factory through `TransportOptions::with_ordered_strategy` to choose the ordered strategy for each transport. The default is `BatchStrategy`. The transport owns the frames and enforces ordering and capacity.
