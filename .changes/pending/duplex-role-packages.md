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

Split client and provider role implementations out of Duplex core into dedicated packages across Rust (`duplex-client`, `duplex-provider`), TypeScript (`@typeport/duplex-client`, `@typeport/duplex-provider`), and .NET (`Typeport.Duplex.Client`, `Typeport.Duplex.Provider`, and their `.Sources` packages). Both roles share the same core channel, exchange engine, transport, and delivery policies without changing the wire format.

**Rust:** `duplex-core` defines protocol descriptors and wire values. `duplex-transport` owns framing, scheduling and output, while `duplex-channel` manages sessions, handlers and exchanges. Call `connect` or `open` on `duplex_client::Client` to obtain a `ClientChannel`, or `listen` on `duplex_provider::Provider` to obtain a `ProviderChannel`. Before listening, register provider migrations with `migrate` and declared handshake handlers with `handle_connect`. Generated bindings serve the role that the target's `role` key or `--role` selects, and check `GENERATED_CODE_1_0` on `duplex-core`, `duplex-transport`, `duplex-channel` and the crate of that role. Only provider bindings include migration adapters. If a crate renames or re-exports a runtime crate, set its path with the `core`, `transport`, `channel`, `client` or `provider` option.

**TypeScript:** `@typeport/duplex-core` defines protocol descriptors and wire values. `@typeport/duplex-transport` handles framing, scheduling and writes. `@typeport/duplex-channel` manages sessions, dispatch, streams and exchanges. Generated bindings import `ClientChannel` from `@typeport/duplex-client` or `ProviderChannel` from `@typeport/duplex-provider`, check `GENERATED_CODE_1_0` and alias imported bases when protocol peer names collide. Only providers include migration adapters. Both roles can handle reverse requests. Clients expose `ClientState`, `ConnectionFailure`, `VersionRefusal`, `VersionConflict` and `VersionSubject`; providers expose `ProviderState`, `OpenHandler`, `OpenDenial` and `Migration`.

**TypeScript ports and relays:** `@typeport/duplex-local-messaging` supplies the port protocol and batch acknowledgments. For custom port drivers, replace `parseDisconnectReason` and `readPortBytes` from `@typeport/duplex-core/port` with `PortRecordCodec.decodeDisconnect` and `PortRecordCodec.decodeBatch`. Use `@typeport/duplex-relay` to forward a route through a transport that tracks write completion. Direct worker connections can omit the relay package.

In an opening handler, replace `ChannelError.deny(refusal)` with `OpenDenial.create(refusal)`. `ChannelErrorKind.Denial` no longer exists. Import failure and version refusal types from `@typeport/duplex-client`. Only client channels have `subscribeFailure`.

Generated TypeScript schemas, binary and JSON codecs, and protocols use private import names and qualify shadowed globals. Major-version adapters refer to each version's declared protocol name.

**.NET:** `Typeport.Duplex.Client` and `Typeport.Duplex.Provider` share `DuplexChannel` and the exchange engine in `Typeport.Duplex.Channel`. `Typeport.Duplex.Core` defines protocol descriptors and wire values, and `Typeport.Duplex.Transport` owns framing, the `Hub` and driver contracts. `Typeport.Duplex.Security` implements the `ITransportSecurity` contract of `Typeport.Duplex.Transport`. Both roles support typed unary calls, declared failures (`CallResult<T, TFailure>`), downloads (`IDownload`), uploads (`IUpload`), bidirectional streams (`IDuplexCall`), reverse requests, per-exchange deadlines, cancellation, `RespondWith`, custom `IPayloadCodec` implementations, and budgeted manual `Hub` execution. Providers can handle declared handshakes asynchronously with `HandleOpen`, whose generated router derives from `ProviderRouter`. Other generated routers derive from `Router`.

The binary role packages pin the exact matching `Typeport.Duplex.Core` version. Their `.Sources` counterparts pin `Typeport.Duplex.Core.Sources` the same way. Both forms include a transitive MSBuild check (`TPD001`) that fails compilation on version mismatches. `duplex-cs`, `typeport-generator-cs`, `typedef-cs`, and `Typeport.Tools` generate both `client` and `provider` roles under `.Client` and `.Provider` namespaces, validate direct imports and C# name collisions (`CsNameTable`), detect duplicate MSBuild output paths, and emit `GeneratedCode_1_0Attribute` together with `GeneratedClientCode_1_0Attribute` or `GeneratedProviderCode_1_0Attribute`.

Regenerate Duplex bindings for all three runtimes. Core no longer supplies the 0.1 or 0.6 Duplex contract markers. In Rust, `duplex-local-messaging` supplies paired ports with explicit batch acknowledgments. Pass a transport and the local channel ID and role to `duplex_relay::Relay::spawn_channel` or `try_spawn_channel`. When the destination has no capacity, the relay pauses the source where supported.

All three runtimes check transport security and signing requirements before making an endpoint routable so incompatible endpoints remain inert until their scheduled local `Insecure` close.
