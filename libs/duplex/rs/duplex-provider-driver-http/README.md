# Duplex HTTP provider

On a Tokio local executor, call `HttpServer::<M>::bind(address, options, configure).await`.
Choose `LongPoll`, `EventStream`, or `ByteStream` for `M`. The first POST creates one provider
transport. `configure` receives `&Transport<HttpDriver<M>>` before startup and returns
`Result<H, E>`. Return the application handles in `H` to keep them alive for the session.
An error aborts preparation and returns HTTP 503. Dropping the server stops the listener and
disconnects its sessions.

`bind_with_options` also accepts transport options. With the `security` feature,
`bind_with_security` takes a fresh Duplex security configuration factory before `configure`.
The listener serves HTTP/1.1 over TCP. Terminate HTTPS at the host or reverse proxy.

`max_backlog` limits retained binary records, including framing. Handing off a response reduces
outstanding bytes. The writer waits for the peer to acknowledge retained records when the next
record needs more space. A record larger than the entire limit ends the session with `Overload`.
HTTP completion is untracked; relays and drain are unavailable.

Pausing reads stops delivery of incoming batches. Empty acknowledgement POSTs and long polls
can still complete. If a paused POST prevents the next acknowledgement, the provider can finish
the current event or binary stream so the next GET carries the updated cursor.
