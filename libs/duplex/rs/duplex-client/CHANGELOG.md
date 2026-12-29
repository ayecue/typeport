# duplex-client

## 1.0.0 · 2026-12-29

### Minor changes

- Use `duplex_client::Client::connect` for a unit handshake or `open` for a declared payload. Success means the `ClientChannel` is attached. It can handle reverse requests. Use `sender()` to obtain a sender for the active connection.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.
