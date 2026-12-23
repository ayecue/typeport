# Duplex .NET

The C# implementation of [`libs/duplex/SPEC.md`](../SPEC.md), split like the Rust crates and npm packages:

| Folder | Project | Contents |
|---|---|---|
| [`duplex-core`](duplex-core/) | `Typeport.Duplex.Core` (namespace `Typeport.Duplex`) | Channels, frames, protocols, transports and the hub |
| [`duplex-driver-stream`](duplex-driver-stream/) | `Typeport.Duplex.Driver.Stream` | `StreamDriver` for batches with length headers over a `System.IO.Stream`, and `TcpProvider` |
| [`duplex-security`](duplex-security/) | `Typeport.Duplex.Security` | `NoiseSecurity`, which encrypts transports; depends on `BouncyCastle.Cryptography` |
| [`duplex-test-support`](duplex-test-support/) | `Typeport.Duplex.TestSupport`, not packed | The generated test protocols, scenarios, fixtures and frame helpers the test projects share |

The libraries target `netstandard2.1` so Unity's Mono can load them. The `sources` folder of each packs a
`Typeport.Duplex.*.Sources` package, its project's `.cs` files for projects that compile them into their own assembly
([docs/releasing.md](../../../docs/releasing.md#source-packages)).

## Provider-only scope

The current implementation serves protocols as their **provider**. It handles notifications in both directions, but does not implement exchanges that wait for a response.

Implemented behavior includes:

- Binary layouts, batches, slices, and aliases.
- Fragmenting outgoing frames and reassembling fragmented incoming frames.
- `Listen`, `Open`/`Ack`/`Refuse`, version and fingerprint negotiation, `Ping`/`Pong`, `Close`, and health checks.
- Validation of client values against declared requirements and limits.
- Rejection of messages that wait for a response as `UnhandledMessage`, or as `MalformedMessage`, `Invalid`, or `UnsupportedVersion` when they cannot be read, violate a requirement, or exceed the connection's minor.
- A TCP provider through duplex-driver-stream's `TcpProvider` and `StreamDriver`, with a varuint length before each batch, matching Rust's `StreamDriver::from_tcp`.
- A bounded send queue per `StreamDriver`. The hub's thread writes a small batch when the TCP socket polls as writable, and a writer thread per connection writes other batches, so a client that stops reading doesn't block the hub's other connections.

Responses, streams, credit, cancellation, timeouts, migrations, handshake payloads, and the client role are not implemented. A protocol with a handshake does not generate.

## Security

`Typeport.Duplex.Security` encrypts transports with the Noise handshake of [`SPEC.md`](../SPEC.md#security), so Rust and TypeScript clients connect with their own `Security`:

```csharp
var security = new NoiseSecurity(
    SecurityRole.Responder,
    identity,
    NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey)
);
var provider = new TcpProvider(hub, endpoint, accept, security);
```

- `identity` is a 32-byte Ed25519 secret; `NoiseSecurity.DerivePublicKey` returns the public key that clients check.
- Without `verify`, any client can connect: the transport is encrypted but not authenticated.
- `signsBatches: true` signs each batch. The client must enable it too.
- One `NoiseSecurity` serves any number of connections. `StreamDriver` and `Transport` take one as well.

A channel whose protocol requires more security than its transport has closes as `Insecure` when it starts. Code generated before 0.6 doesn't specify whether a protocol requires signed batches, so regenerate the providers of protocols that declare `security`.

The hub's thread encrypts and decrypts, so large messages delay its other connections. `Typeport.Duplex.Core` doesn't depend on a cryptography library; another `ITransportSecurity` can replace `NoiseSecurity`.

### TLS

To encrypt a connection, authenticate a `System.Net.Security.SslStream` and pass it to `StreamDriver`'s constructor. The client then needs TLS too. The channel can't detect the encryption of the stream, so protocols that require security still close as `Insecure`.

## Runtime API

A `Hub` runs a thread's transports and channels. Their work runs as hub tasks, and each task's writes form one batch per transport. Other threads submit work with `Hub.Post`.

- `Hub.Start` runs the hub on its own thread.
- `Hub.RunReadyWork` runs due work on the calling thread; tests use it with a manual clock.

`Transport.Receive` applies a batch's control frames and handles its messages for up to 1 ms or 1024 messages. The hub handles the remaining messages in later tasks, alternating between its transports, and drops them if their transport disconnects first. Due timers run between tasks, so sustained traffic can't delay health checks indefinitely.

A channel's `Send` throws a `ChannelException` with `ErrorCode.Overload` once 16 MiB await transmission. Within a router's method, the hub ignores that exception and drops the message; a task passed to `Hub.Post` must catch it. A driver that queues batches implements `IQueuingDriver`, so its unwritten bytes count toward the limit.

`StreamDriver.Dispose` disconnects the transport, then closes the stream after writing the batches already sent, or after 5 seconds.

The cross-language scheduling and batching contract is defined in [`SPEC.md`](../SPEC.md#runtime).

## Generated code

`typeport generate cs`, or the `TypeportProtocol` items of `Typeport.Tools` ([generation.md](../../../docs/generation.md)), generates the provider's module of a [protocol definition](../../../docs/protocols.md), `Calculator.Provider.g.cs`, with the `libs/duplex/rs/duplex-cs` crate, using the same resolved plan as the TypeScript generator. A protocol target sets `role = "provider"`; C# has no client role. Output includes:

- Types and their binary codecs.
- Messages and the protocol's `ProtocolDefinition`.
- A provider router with one method per received notification.
- A provider channel with a `Send` method per notification its client handles.
- Tag and field metadata for routing and conversion without reflection.

Generated code qualifies core types with `global::Typeport.Duplex.`, preventing project types from shadowing them.

### Tags

Generated C# exposes [definition tags](../../../docs/protocols.md#tags) as data:

| Definition item | C# metadata |
|---|---|
| Protocol | `ProtocolDefinition.Tags` |
| Message | `MessageType.Tags`, `MessageType.Fields`, and `MessageType.Create` |
| Struct | `StructType.Tags`, `StructType.Fields`, and `StructType.Create` |
| Union | `UnionType.Tags` and its `VariantType` values |
| Enum | `{Enum}Codec.EnumType.Tags` and its `MemberType` values |
| Message, struct, or variant field | `FieldType`, with its name, property type, tags, and `Get` method |
| Union variant | `VariantType.Tags` and `VariantType.Fields` |
| Enum member | `MemberType.Tags` and `MemberType.Value` |

`MessageType.Create` and `StructType.Create` construct values from field values. `FieldType.Get` reads a field from an existing value.

### Regenerating checked-in code

The crate that owns a protocol writes its C# from a generator test. Run the listed command from the repository root:

| Generated files | Command |
|---|---|
| `duplex-core/src/Definition.g.cs` from `libs/duplex/core` | `UPDATE_CS=1 cargo test -p duplex-core --test main cs::` |
| `duplex-test-support/src/Generated/*.g.cs` for the conformance calculator, measure, vault and sensor tags providers, and the layouts and units schemas | `UPDATE_CS=1 cargo test -p duplex-core --test main cs::` |

`DUPLEX_DOTNET` in the root [`.cargo/config.toml`](../../../.cargo/config.toml) selects the output folder.

## Including the core in a Unity plugin

Unity loads one assembly per plugin, so a plugin compiles the core sources into its own assembly, together with those of typecast-core, typecast-binary, typecast-stream and typedef-core, which the core and the generated types use, and those of duplex-driver-stream for its drivers. A plugin that encrypts also adds `duplex-security` and ships `BouncyCastle.Cryptography.dll`. From NuGet, the plugin references `Typeport.Duplex.Driver.Stream.Sources`, which brings the source packages of the others:

```xml
<PackageReference Include="Typeport.Duplex.Driver.Stream.Sources" Version="0.2.0" />
```

From a checkout of this repository, it compiles the folders themselves. `$(Typeport)`, the repository root, is defined by the root `Directory.Build.props`:

```xml
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-core/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-core/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-core/src/bin/**" LinkBase="duplex" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-driver-stream/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-driver-stream/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-driver-stream/src/bin/**" LinkBase="duplex" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-core/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-core/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-core/src/bin/**" LinkBase="typecast" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-binary/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-binary/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-binary/src/bin/**" LinkBase="typecast" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-stream/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-stream/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-stream/src/bin/**" LinkBase="typecast" />
<Compile Include="$(Typeport)libs/typedef/dotnet/typedef-core/src/**/*.cs" Exclude="$(Typeport)libs/typedef/dotnet/typedef-core/src/obj/**;$(Typeport)libs/typedef/dotnet/typedef-core/src/bin/**" LinkBase="typedef" />
```

## Tests

From the repository root, run:

```sh
dotnet test --project libs/duplex/dotnet/duplex-core/tests/Typeport.Duplex.Core.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-driver-stream/tests/Typeport.Duplex.Driver.Stream.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-security/tests/Typeport.Duplex.Security.Tests.csproj
```

| Suite | Coverage |
|---|---|
| `ScenarioTests` | Runs calculator major 1 provider scenarios from `libs/duplex/scenarios` whose `requires` entries are supported by `Scenario.SupportedRequirements`: `health-check` and `fragments`. The suite requires at least 18 applicable scenarios and uses the same expectations as the Rust and TypeScript runners. |
| `FixtureTests` | Reads and writes `libs/duplex/fixtures/binary.json`, lists fixtures for omitted features such as declared failures, handshakes, and security, and checks that every fixture is accounted for. |
| `TagTests` | Checks tags, fields, and construction using `libs/duplex/fixtures/tags` and test support's `Generated/Sensor.Provider.g.cs`. |
| `FragmentTests` | Handles a notification of another channel that arrives between fragments of an earlier notification. |
| `SchedulingTests` | Yields to other transports after 1 ms or 1024 messages, and preserves arrival order across the yield. |
| `QueuedBytesTests` | Counts a driver's queued bytes toward the 16 MiB limit, and delays the connection and its queued notifications at the limit. |
| `TcpTests` (duplex-driver-stream) | Serves a raw TCP client. |
| `RustClientTests` (duplex-driver-stream) | Builds and serves duplex-driver-stream's `tcp-user` example, a Rust core client, over TCP, without encryption and with signed Noise batches. |
| `SecureSessionTests` (duplex-security) | Writes the secure fixtures of `binary.json`, and refuses changed, truncated and repeated messages and untrusted identities. |
| `TransportTests` (duplex-security) | Queues batches until the handshake completes, and closes channels as `Insecure`. |
