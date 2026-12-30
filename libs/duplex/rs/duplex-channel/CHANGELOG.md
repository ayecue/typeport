# duplex-channel

## 1.0.1 · 2026-12-30

### Patch changes

- Report `VersionMismatch` when a client and provider run different Duplex core majors, such as 0.6 and 1.0, instead of retrying until `Timeout`. Providers refuse core 1 clients, and clients close when a provider of another core major listens. Secure transports report `VersionMismatch` instead of `Insecure`. The client's version refusal identifies the peer to update.
- typeport-cli, duplex-cs, duplex-protocol, duplex-ts, typeport-generator-core, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary-layout-cs, typecast-json-cs, typedef-cs, typedef-rs, typedef-schema, typedef-ts: Fix generated protocol migrations that move fields into or out of a flattened struct. Rust migrations with text or lists didn't compile, and TypeScript and C# migrations left out the flattened fields. Rust migrations no longer trigger the Clippy lints `needless_question_mark`, `redundant_field_names` and `ptr_arg`.

  A `manual field` rule on a flattened struct now works in every language. Rust migrations ignored the result of the method you implement, and TypeScript and C# migrations had no method. If your schema has such a rule, its TypeScript or C# migration has a new abstract method to implement.

  C# migrations that convert several optional or nullable fields of one message, struct or variant now compile.

  C# code for a field filled with `map` from a `bool` now compiles, in migrations and in the JSON and binary codecs.

  `typeport generate` now reports a protocol version of encoding revision 0 as an error instead of panicking.

## 1.0.0 · 2026-12-29

### Minor changes

- Use the shared `Channel` for sessions, message handlers, requests, streams and health checks. `duplex-client` and `duplex-provider` create it and add the operations of their role.

  `Channel::send` returns `Overload` when the transport has no capacity. Stream writers wait instead, and `respond_with` waits before it constructs the response. `Channel::drain` waits for the pending writes of the transport.

  The `handler` feature adds `HandlerThread`, which runs blocking handlers on their own thread.

- Stream writers borrow codec metadata. Timed response streams now refresh the deadline for every item in `send_all`. This adds a clock read per item and can reduce bulk throughput, but a slow iterator can no longer extend the deadline after the last item.

- Time spent waiting for response credit is excluded from the handler timeout. Once credit returns, waiting for transport capacity consumes the remaining interval.

- Dropping a blocked send resumes the handler timeout. Clock callbacks can cancel an exchange safely, and expiring one request cannot reject another whose deadline just changed.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.

- Stream completion and failure values must be `'static`. A rejection missing the violation required by `Invalid` becomes `HandlerFailure`.

- Use `send_all` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
