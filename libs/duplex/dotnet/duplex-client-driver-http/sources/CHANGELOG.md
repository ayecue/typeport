# Typeport.Duplex.Client.Driver.Http.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Use `HttpDriver` with `ClientHttpOptions` to connect by long polling, server-sent events or binary streaming. POST requests run serially.

- Streaming GETs reopen after clean EOF only when the receive cursor advances. Empty long polls repeat. The client never replays an interrupted POST.
