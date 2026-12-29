# duplex-provider-driver-websocket

## 1.0.0 · 2026-12-29

### Minor changes

- Accept Duplex providers over WebSocket on Tokio. `WebSocketListener` accepts single connections and `WebSocketServer::serve_tcp` serves them on a `WorkerPool`. `ProviderOptions` sets the path, `OriginPolicy`, message limits and maximum number of connections.

  `ProviderConnection::adopt_stream` and `adopt_parts` prepare a transport from a WebSocket that another server, such as axum, accepted. The caller must validate its path and origin.
