# duplex-relay

## 1.0.0 · 2026-12-29

### Minor changes

- `Relay` forwards the batches of a channel between a transport and a `duplex-local-messaging` port without decoding messages. Use `Relay::spawn` for a typed peer, or `spawn_channel` with a channel ID and the local role.

  A relay requires a driver that tracks write completion. If registration fails, `try_spawn` and `try_spawn_channel` return a `RelayError` without invoking the port callback.

- Relays reserve room for the entire batch before forwarding any slice. If the destination cannot accept it, forwarding waits and the relay pauses reads where supported.
