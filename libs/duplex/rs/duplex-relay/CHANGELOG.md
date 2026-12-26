# duplex-relay

## 1.0.0 · 2026-12-25

### Minor changes

- `Relay` forwards the batches of a channel between a transport and a `duplex-local-messaging` port without decoding messages. Use `Relay::spawn` for a typed peer, or `spawn_channel` with a channel ID and the local role.

  A relay requires a driver that tracks write completion. It pauses the source while the destination has no capacity. `try_spawn` and `try_spawn_channel` return a `RelayError` before they pass a port to `spawn`.
