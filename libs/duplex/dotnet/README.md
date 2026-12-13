# Duplex .NET

The C# implementation of [`libs/duplex/SPEC.md`](../SPEC.md), split like the Rust crates and npm packages:

| Folder | Project | Contents |
|---|---|---|
| [`duplex-core`](duplex-core/) | `Typeport.Duplex.Core` (namespace `Typeport.Duplex`) | Channels, frames, protocols, transports and the hub |
| [`duplex-driver-stream`](duplex-driver-stream/) | `Typeport.Duplex.Driver.Stream` | `StreamDriver` for batches with length headers over a `System.IO.Stream`, and `TcpProvider` |
| [`duplex-test-support`](duplex-test-support/) | `Typeport.Duplex.TestSupport`, not packed | The generated test protocols, scenarios, fixtures and frame helpers the test projects share |

The libraries target `netstandard2.1` so Unity's Mono can load them. `duplex-core/sources` and
`duplex-driver-stream/sources` pack `Typeport.Duplex.Core.Sources` and `Typeport.Duplex.Driver.Stream.Sources`, their
projects' `.cs` files for projects that compile them into their own assembly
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

Responses, streams, credit, cancellation, timeouts, migrations, handshake payloads, security, and the client role are not implemented. A protocol with a handshake does not generate. A channel whose protocol requires security closes as `Insecure` when it starts.

## Runtime API

A `Hub` runs a thread's transports and channels. Their work runs as hub tasks, and each task's writes form one batch per transport. Other threads submit work with `Hub.Post`.

- `Hub.Start` runs the hub on its own thread.
- `Hub.RunReadyWork` runs due work on the calling thread; tests use it with a manual clock.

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
| `duplex-test-support/src/Generated/*.g.cs` for the conformance calculator, measure and sensor tags providers, and the layouts and units schemas | `UPDATE_CS=1 cargo test -p duplex-core --test main cs::` |

`DUPLEX_DOTNET` in the root [`.cargo/config.toml`](../../../.cargo/config.toml) selects the output folder.

## Including the core in a Unity plugin

Unity loads one assembly per plugin, so a plugin compiles the core sources into its own assembly, together with those of typecast-core, typecast-binary, typecast-stream and typedef-core, which the core and the generated types use, and those of duplex-driver-stream for its drivers. From NuGet, the plugin references `Typeport.Duplex.Driver.Stream.Sources`, which brings the source packages of the others:

```xml
<PackageReference Include="Typeport.Duplex.Driver.Stream.Sources" Version="0.1.3" />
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
```

| Suite | Coverage |
|---|---|
| `ScenarioTests` | Runs calculator major 1 provider scenarios from `libs/duplex/scenarios` whose `requires` entries are supported by `Scenario.SupportedRequirements`: `health-check` and `fragments`. The suite requires at least 18 applicable scenarios and uses the same expectations as the Rust and TypeScript runners. |
| `FixtureTests` | Reads and writes `libs/duplex/fixtures/binary.json`, lists fixtures for omitted features such as declared failures, handshakes, and security, and checks that every fixture is accounted for. |
| `TagTests` | Checks tags, fields, and construction using `libs/duplex/fixtures/tags` and test support's `Generated/Sensor.Provider.g.cs`. |
| `FragmentTests` | Handles a notification of another channel that arrives between fragments of an earlier notification. |
| `TcpTests` (duplex-driver-stream) | Serves a raw TCP client. |
| `RustClientTests` (duplex-driver-stream) | Builds and serves duplex-driver-stream's `tcp-user` example, a Rust core client, over TCP. |
