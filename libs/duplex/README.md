# duplex

Versioned protocols between a client and a provider: a `model.protocol` declares a protocol's peers, messages, streams
and types ([docs/protocols.md](../../docs/protocols.md)), generators write its bindings ([docs/generation.md](../../docs/generation.md)), and the runtime carries its
channels over any transport in batches of binary frames ([SPEC.md](SPEC.md)).

## Rust crates (`rs/`)

| Crate | Contents |
|---|---|
| [`duplex-protocol`](rs/duplex-protocol) | The parser, checks, versions and generation plan of protocol definitions |
| [`duplex-core`](rs/duplex-core) | Hubs, transports, channels, streams, negotiation, health checks and security |
| [`duplex-rs`](rs/duplex-rs), [`duplex-ts`](rs/duplex-ts), [`duplex-cs`](rs/duplex-cs) | The Rust, TypeScript and C# bindings of a protocol |
| [`duplex-scheduler`](rs/duplex-scheduler) | Clocks, sleeps, deferred callbacks and timers for Tokio, browsers and manual test runtimes |
| [`duplex-tokio`](rs/duplex-tokio) | What the Tokio drivers share: worker-thread hubs, accept retries, read backpressure |
| [`duplex-driver-stream`](rs/duplex-driver-stream) | Byte streams: standard input and output, TCP, custom streams, and spawned-channel ports |
| [`duplex-driver-http`](rs/duplex-driver-http), [`duplex-driver-websocket`](rs/duplex-driver-websocket) | HTTP and WebSocket providers |
| [`duplex-driver-web`](rs/duplex-driver-web) | `postMessage` in browsers: workers and relayed ports |
| [`duplex-driver-memory`](rs/duplex-driver-memory) | Transport pairs for peers on one thread |
| [`duplex-test-support`](rs/duplex-test-support) | Test helpers, published for the tests of other projects: an in-memory driver, a manual clock and scheduler, a frame codec, generated-file checks (`GeneratedFolder`, `UPDATE_TS`, `UPDATE_CS`, `UPDATE_RS`, `UPDATE_GREYSCRIPT`) and the fixture protocols; the helpers that read fixture files work inside this repository alone |

## TypeScript packages (`ts/`)

The client side: `@typeport/duplex-core` and the drivers for streams, HTTP, WebSocket and workers; see
[ts/README.md](ts/README.md).

## .NET projects (`dotnet/`)

The provider side: `Typeport.Duplex.Core`, `Typeport.Duplex.Driver.Stream` and the shared test support; see
[dotnet/README.md](dotnet/README.md).

## Definitions and conformance

| Folder | Contents |
|---|---|
| [`core/`](core) | The schema of batches and frames, which every runtime generates its frame types from |
| [`fixtures/`](fixtures) | Conformance protocols and schemas, and [`binary.json`](fixtures/binary.json), the encodings every runtime reads and writes |
| [`scenarios/`](scenarios) | Executable channel scenarios that the Rust, TypeScript and C# runners replay |
| [`schema/`](schema) | JSON schemas of `binary.json` and the scenario files |

## Tests and generated files

From the repository root:

```sh
cargo nextest run -p duplex-core
pnpm --filter @typeport/duplex-core test
dotnet test --project libs/duplex/dotnet/duplex-core/tests/Typeport.Duplex.Core.Tests.csproj
make generate
```
