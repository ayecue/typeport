# Typeport.Duplex.Channel.Sources

## 1.0.1 · 2026-12-30

### Patch changes

- duplex-channel, duplex-client, duplex-transport, @typeport/duplex-channel, @typeport/duplex-client, @typeport/duplex-transport, Typeport.Duplex.Channel, Typeport.Duplex.Client, Typeport.Duplex.Transport: Report `VersionMismatch` when a client and provider run different Duplex core majors, such as 0.6 and 1.0, instead of retrying until `Timeout`. Providers refuse core 1 clients, and clients close when a provider of another core major listens. Secure transports report `VersionMismatch` instead of `Insecure`. The client's version refusal identifies the peer to update.
- typeport-cli, duplex-cs, duplex-protocol, duplex-ts, typeport-generator-core, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary-layout-cs, typecast-json-cs, typedef-cs, typedef-rs, typedef-schema, typedef-ts: Fix generated protocol migrations that move fields into or out of a flattened struct. Rust migrations with text or lists didn't compile, and TypeScript and C# migrations left out the flattened fields. Rust migrations no longer trigger the Clippy lints `needless_question_mark`, `redundant_field_names` and `ptr_arg`.

  A `manual field` rule on a flattened struct now works in every language. Rust migrations ignored the result of the method you implement, and TypeScript and C# migrations had no method. If your schema has such a rule, its TypeScript or C# migration has a new abstract method to implement.

  C# migrations that convert several optional or nullable fields of one message, struct or variant now compile.

  C# code for a field filled with `map` from a `bool` now compiles, in migrations and in the JSON and binary codecs.

  `typeport generate` now reports a protocol version of encoding revision 0 as an error instead of panicking.

## 1.0.0 · 2026-12-29

### Minor changes

- The `Typeport.Duplex.Channel.Sources` package provides `Typeport.Duplex.DuplexChannel` for both roles. It manages sessions, dispatch, health checks and exchanges. Use `CallResult<T, TFailure>` for declared failures and `IDownload`, `IUpload` or `IDuplexCall` for streams.

- Use `RespondWith` to wait for capacity before building a response. Custom `IPayloadCodec` implementations write into private storage. The channel reuses codec operations across stream items and avoids a callback allocation per item.

- Time spent waiting for response credit is excluded from the handler timeout. Once credit returns, waiting for transport capacity consumes the remaining interval.

- A rejection without the violation required by `Invalid` becomes `HandlerFailure`. A rejection that cannot fit the frame limit or exceeds the limit of 16,384 deferred rejections closes the affected channel with `Overload`.

- Use `WriteAllAsync` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
