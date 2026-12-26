# Duplex HTTP client

Create `HttpDriver::<M>::new(HttpOptions::new(url))?` and pass the driver to
`Transport::prepare(driver, transport_options)`. Register clients through `owner.transport()`
before calling `owner.start()?`. Use `LongPoll`, `EventStream`, or `ByteStream` for `M`.
HTTP supports client attachments and reverse protocol traffic. Completion is untracked;
relays and drain are unavailable.

Native applications use a Tokio local executor, Hyper and rustls. The client checks HTTPS
certificates against WebPKI roots and optional DER certificates in `additional_roots`.
Wasm uses global Fetch, Web Streams and AbortController. The host validates HTTPS.
Duplex record security is independently available through `security`.

The client serializes POSTs. A pending application POST holds write capacity until its response
finishes. On a one-way stream the client can also acknowledge downstream progress with an empty
POST after initialization. An interrupted POST ends the transport without replay.

When an event or binary stream ends cleanly after advancing the cursor, the client opens a new
GET with the same transport ID and the last contiguous sequence. This lets the provider reclaim
space even while a POST waits for reads to resume. A GET that ends cleanly without advancing
the cursor ends the transport, including when it contained only heartbeats or duplicates.
A truncated record is a framing error.
