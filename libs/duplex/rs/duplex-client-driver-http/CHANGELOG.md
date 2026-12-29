# duplex-client-driver-http

## 1.0.0 · 2026-12-29

### Minor changes

- Connect Duplex clients over HTTP, with Hyper and rustls on Tokio and with Fetch in WebAssembly. Create `HttpDriver::<M>::new(options)` with `LongPoll`, `EventStream` or `ByteStream` as `M`, and pass it to `Transport::prepare`.

  The client sends one POST at a time and does not replay an interrupted one. Relays and `drain` are unavailable because HTTP does not track write completion.

- Streaming GETs reopen after clean EOF only when the receive cursor advances. Empty long polls repeat. The client never replays an interrupted POST.
