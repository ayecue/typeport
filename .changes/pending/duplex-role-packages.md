---
rs/duplex-core: none
rs/duplex-transport: none
rs/duplex-channel: none
rs/duplex-local-messaging: none
rs/duplex-relay: none
rs/duplex-client: none
rs/duplex-provider: none
rs/duplex-rs: none
rs/duplex-ts: none
rs/duplex-cs: none
rs/duplex-test-support: none
rs/typeport-generator-rs: none
rs/typeport-generator-ts: none
rs/typeport-generator-cs: none
rs/typedef-ts: none
rs/typecast-ts: none
rs/typecast-binary-layout-ts: none
rs/typecast-binary-ts: none
rs/typecast-json-ts: none
ts/@typeport/typecast-binary: none
ts/@typeport/typecast-json: none
rs/typedef-cs: none
rs/typeport-cli: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-channel: none
ts/@typeport/duplex-local-messaging: none
ts/@typeport/duplex-relay: none
ts/@typeport/duplex-client: none
ts/@typeport/duplex-provider: none
dotnet/Typeport.Duplex.Core: none
dotnet/Typeport.Duplex.Core.Sources: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
dotnet/Typeport.Duplex.Channel: none
dotnet/Typeport.Duplex.Channel.Sources: none
dotnet/Typeport.Duplex.Client: none
dotnet/Typeport.Duplex.Client.Sources: none
dotnet/Typeport.Duplex.Provider: none
dotnet/Typeport.Duplex.Provider.Sources: none
dotnet/Typeport.Duplex.Security: none
dotnet/Typeport.Duplex.Security.Sources: none
dotnet/Typeport.Tools: none
---

Regenerate Duplex bindings with `--role client` or `--role provider` and install the matching role package. The 1.0 bindings require the new Core, Transport, Channel and role contracts. Both roles can send requests. Only providers generate migration adapters. The wire format is unchanged.

- Rust: use `duplex_client::Client` or `duplex_provider::Provider`. Register migrations before listening.
- TypeScript: use `HandshakeDenial.create` in handshake handlers. Import failure types from `@typeport/duplex-client` and port codecs from `@typeport/duplex-local-messaging`. Protocol bindings now apply `packages` mappings to Typecast and Typedef imports, including version markers. Regenerate bindings to use numeric enums for security levels and field metadata. Use enum members for version refusals, handshake states, event kinds, log levels and metric sample states. Their runtime values are now numbers.
- .NET: reference `Typeport.Duplex.Client` or `Typeport.Duplex.Provider`. Match the Core version and use the same package variant throughout. Generated classes use the `.Client` and `.Provider` namespaces.
