# duplex-transport

## 1.0.0 · 2026-12-25

### Minor changes

- Run Duplex transports without the channel runtime. The crate provides `Transport`, the `Driver` contract, framing, dispatch, bounded output and, with the `security` feature, Noise encryption.

  `Transport::prepare` returns a `PreparedTransport`. Register endpoints on its `transport()`, then call `start` to enable input. Dropping it before `start` ends the transport and its channels with `ClosedChannel`.

  Drivers accept one record at a time through `submit(batch, sequence)` and return `Submission::Failed(ErrorCode::Overload)` for a record they cannot accept. `Transport::drain` waits until a tracked driver has completed all writes.
