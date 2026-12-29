# duplex-client-driver-websocket

## 1.0.0 · 2026-12-29

### Minor changes

- Connect Duplex clients over WebSocket. `WebSocketConnector` opens `ws` and `wss` connections on Tokio, or uses an existing stream such as a proxy tunnel. `BrowserConnector` uses the browser's WebSocket in WebAssembly.

  `adopt_stream` and `adopt_parts` of `WebSocketConnector` prepare a transport from a native WebSocket that is already connected.
