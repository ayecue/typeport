# duplex-provider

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

- Register migrations with `migrate` and handshake handlers with `handle_connect` before calling `duplex_provider::Provider::listen`. The resulting `ProviderChannel` can issue reverse requests.

- Providers activate a session when its acknowledgment commits. Repeated opens cannot replace a pending acceptance, and queued messages cannot cross into a replacement session.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.
