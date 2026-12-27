# duplex-client-driver-http

## 1.0.0 · 2026-12-25

### Minor changes

- Connect a Duplex client with Fetch in browsers and Node. `HttpDriver` posts outgoing batches and reads responses through long polling, server-sent events or a streamed binary body.

- Streaming GETs reopen after clean EOF only when the receive cursor advances. Empty long polls repeat. The client never replays an interrupted POST.
