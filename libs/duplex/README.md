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
| [`duplex-tokio`](rs/duplex-tokio) | What the Tokio drivers share: worker-thread hubs, accept retries, read backpressure, and `LocalThread`/`LocalCaller`, which run closures from any thread on a thread whose `LocalSet` owns `!Send` state such as a transport |
| [`duplex-driver-stream`](rs/duplex-driver-stream) | Byte streams: standard input and output, TCP, custom streams, and spawned-channel ports |
| [`duplex-driver-process`](rs/duplex-driver-process) | Workers running as child processes over standard input and output, with host and worker APIs; the host also starts plain processes, without a duplex transport, with the same environment, tree kill and exit |
| [`duplex-driver-http`](rs/duplex-driver-http), [`duplex-driver-websocket`](rs/duplex-driver-websocket) | HTTP and WebSocket providers |
| [`duplex-driver-web`](rs/duplex-driver-web) | `postMessage` in browsers: workers and relayed ports |
| [`duplex-driver-memory`](rs/duplex-driver-memory) | Transport pairs for peers on one thread |
| [`duplex-test-support`](rs/duplex-test-support) | Test helpers, published for the tests of other projects: an in-memory driver, a manual clock and scheduler, a frame codec, generated-file checks (`OutputFolder`, `UPDATE_TS`, `UPDATE_CS`, `UPDATE_RS`, `UPDATE_GREYSCRIPT`) and the fixture protocols; the helpers that read fixture files work inside this repository alone |

### Driver features

No driver enables a feature by default: a program enables the side or the transport it uses.

| Crate | Feature | Contents |
|---|---|---|
| `duplex-driver-stream` | `stdio` | `StreamDriver::from_stdio`, and `from_reserved_stdio`, which points the process's standard output at standard error so that stray prints can't break the transport |
| | `security` | Noise-secured stream transports |
| `duplex-driver-process` | `host` | The side that starts the worker: `Command`, `Process`, `ProcessThread`, and `PlainProcess` for a process without a duplex transport |
| | `worker` | The side that is the worker: `Worker`, `PanicPolicy`, `HandlerThread` |
| `duplex-driver-web` | `worker` | The side that is a worker: `WorkerScope`, `WorkerListener`, `EventLoop` |
| | `security` | Noise-secured transports |

`from_tcp`, `create_transport`, `PortDriver` and `PostMessageDriver` need no feature. The HTTP, WebSocket and memory
drivers have none: each is one side already. The process driver's features name its sides rather than the protocol
roles, since either side can be a protocol's client or provider, often both on one transport.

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
