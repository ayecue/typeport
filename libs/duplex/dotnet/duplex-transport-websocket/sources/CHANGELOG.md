# Typeport.Duplex.Transport.WebSocket.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- `WebSocketConnection` owns an open socket. Each binary message carries one batch. `WebSocketLimits` bounds message size and the driver pauses input when the hub falls behind. Await `Completion` for socket release.
