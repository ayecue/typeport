# duplex-transport-websocket

## 1.0.0 · 2026-12-29

### Minor changes

- Provides the `WebSocketDriver` that the client and provider WebSocket drivers share, with one binary message per Duplex batch. `WebSocketConnection::from_stream` and `from_parts` adopt an existing native WebSocket.

  The native driver tracks write completion and supports relays and `drain`; the browser driver does not. `MessageLimits` bounds the batch size and the pending bytes.
