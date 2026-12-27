# Typeport.Duplex.Client.Driver.WebSocket.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Open a socket with `WebSocketConnector.ConnectAsync` and pass a cancellation token to set a deadline. Use `WebSocketConnector.Prepare` on the hub before attaching channels.
