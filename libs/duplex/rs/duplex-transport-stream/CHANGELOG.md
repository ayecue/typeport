# duplex-transport-stream

## 1.0.0 · 2026-12-25

### Minor changes

- Provides the `StreamDriver` that the client and provider stream drivers share, with length-delimited records over connected Tokio byte streams. To run both roles on one connection, pass `Mixed::new(ClientStream, ProviderStream)` to `StreamDriver::prepare_tcp`.

  The driver tracks write completion and returns `Overload` for a record that exceeds its capacity. `disconnect_event` completes after a clean EOF once earlier messages are dispatched.
