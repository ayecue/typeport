# duplex-channel

## 1.0.0 · 2026-12-25

### Minor changes

- Use the shared `Channel` for sessions, message handlers, requests, streams and health checks. `duplex-client` and `duplex-provider` create it and add the operations of their role.

  `Channel::send` returns `Overload` when the transport has no capacity. Stream writers wait instead, and `respond_with` waits before it constructs the response. `Channel::drain` waits for the pending writes of the transport.

  The `handler` feature adds `HandlerThread`, which runs blocking handlers on their own thread.
