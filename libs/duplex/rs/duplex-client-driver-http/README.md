# Duplex HTTP client

Match the provider’s downstream mode: `ByteStream`, `EventStream` or `LongPoll`. For the [calculator client](https://github.com/ayecue/typeport/blob/main/libs/duplex/README.md#startup-order):

```rust
let driver = HttpDriver::<ByteStream>::new(HttpOptions::new(url))?;
let owner = Transport::prepare(driver, TransportOptions::default());
let user = Client::<User, _>::new(owner.transport(), ChannelOptions::default()).connect()?;
let transport = owner.start()?;
```

Native clients run on a Tokio `LocalSet`. Extend the WebPKI roots with DER certificates in `HttpOptions::additional_roots`. Wasm needs Fetch, Web Streams and AbortController; the host verifies HTTPS. Enable `security` for Duplex record protection.

The client serializes POSTs and can acknowledge incoming records with an empty POST. Each application POST holds write capacity until its response completes. An interrupted POST ends the transport without replay. After clean EOF, a streaming GET resumes only if the [receive cursor](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#http-receive-cursor) advanced. HTTP writes are untracked, so `drain()` and relays are unavailable.
