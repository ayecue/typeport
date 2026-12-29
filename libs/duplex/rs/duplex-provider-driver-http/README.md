# Duplex HTTP provider

On a Tokio `LocalSet`, bind the [client’s mode](https://github.com/ayecue/typeport/blob/main/libs/duplex/rs/duplex-client-driver-http/README.md):

```rust
let server = HttpServer::<ByteStream>::bind(address, options, |transport| {
    Provider::<Calculator, _>::new(transport, ChannelOptions::default()).listen()
}).await?;
```

The first POST runs this callback before the transport starts. Register handlers before `listen()`. Return channel handles to keep them alive for the session. An error yields HTTP 503. Dropping `server` closes the listener and all sessions.

Terminate HTTPS upstream of the HTTP/1.1 listener. `bind_with_options` accepts transport options. With `security`, `bind_with_security` also takes a per-session security factory.

`max_backlog` counts framed records until the [client acknowledges them](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#http-receive-cursor). Writes wait for space. A single record over the limit ends the session with `Overload`. If paused reads block a POST, the server can end the stream so the next GET acknowledges progress. HTTP supports neither relays nor `drain()`.
