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

- Share session management, health checks, message dispatch, exchanges and stream credit across client and provider channels. Both roles can receive requests and send responses on the same connection.

- Import `RouteContext`, `IncomingStream`, `ResponseStream`, `StreamWriter` and `ResponseWriter` with `import type`. Use `state.kind === ConnectionStateKind.Active` to narrow connection state. The state interfaces no longer have constructors.

- Use `sendPrompt` for prompt delivery and `context.respondWith` to wait for capacity before constructing a result. The channel rechecks the exchange after capacity and codec callbacks. Response writes waiting for credit no longer keep scheduling timeout checks.

- A handler’s `ChannelError.createInvalid` preserves its violation. An `Invalid` rejection missing the required violation becomes `HandlerFailure`.

- Use `sendAll` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
