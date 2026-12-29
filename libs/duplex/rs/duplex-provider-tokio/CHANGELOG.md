# duplex-provider-tokio

## 1.0.0 · 2026-12-29

### Minor changes

- Accept TCP connections for Duplex providers. `Acceptor` retries failed accepts, and `Server::serve_tcp` dispatches accepted sockets to a `duplex-tokio` `WorkerPool`. Dropping the server future closes the listener and cancels its connections.
