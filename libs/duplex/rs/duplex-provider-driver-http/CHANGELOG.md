# duplex-provider-driver-http

## 1.0.0 · 2026-12-25

### Minor changes

- Serve Duplex providers over HTTP on Tokio with `HttpServer::<M>::bind`. Choose `LongPoll`, `EventStream` or `ByteStream` as `M`. The callback registers the providers of each session before input starts.

  `max_backlog` limits the bytes retained for replay. The writer waits for the peer to acknowledge earlier records when space is temporarily unavailable. A record larger than the limit ends the session with `Overload`. Relays and `drain` are unavailable because HTTP does not track write completion.

- The provider can end a GET to receive acknowledgments while a POST waits for capacity.
