# duplex

Versioned protocols between a client and a provider: a `model.protocol` declares a protocol's peers, messages, streams
and types ([docs/protocols.md](../../docs/protocols.md)), generators write its bindings ([docs/generation.md](../../docs/generation.md)), and the runtime carries its
channels over any transport in batches of binary frames ([SPEC.md](SPEC.md)).

## Channel roles and drivers

The client sends `Open` and the provider accepts or refuses it. The driver determines which roles can attach:

| Transport                  | Rust                | TypeScript          | .NET                |
| -------------------------- | ------------------- | ------------------- | ------------------- |
| TCP and other byte streams | Client and provider | Client and provider | Client and provider |
| Worker ports               | Client and provider | Client and provider | Client and provider |
| HTTP and WebSocket         | Client and provider | Client and provider | Client and provider |

The Rust TCP examples connect a socket and attach a [client](rs/duplex-client-driver-stream/examples/tcp-user.rs), or accept
one and attach [providers](rs/duplex-provider-driver-stream/examples/tcp-provider.rs). In the [Node TCP example](ts/duplex-channel/bench/tcp.ts#L27-L33),
the connecting socket runs `CalculatorChannel` from the generated provider bindings and the accepted socket runs
`UserChannel` from the client bindings. Their base classes come from
[`@typeport/duplex-provider`](ts/duplex-provider/src/channel.ts) and [`@typeport/duplex-client`](ts/duplex-client/src/channel.ts).
The [protocol](fixtures/calculator/model.protocol#L5-L40) determines which messages each peer can send.

## Delivery

Use ordinary sends for transactions and events. A prompt send requests an earlier flush
of ordered traffic. Use snapshots only for independent updates such as the current
position of an entity. Declare the key on the notification:

```text
message Position { id: u32, x: f32, y: f32 } snapshot by id
```

Generated bindings read the key from the message. An ordinary send of `Position`
still delivers every value. See [protocol compatibility](../../docs/protocols.md#snapshot-notifications).

| Operation | Rust | TypeScript | .NET |
|---|---|---|---|
| Send with an early flush | `send_prompt` | `sendPrompt` | `SendPrompt` |
| Register a strategy on the transport | `sender.register_snapshots(limits)` | `registerStrategy(new Snapshots(limits))` | `var snapshots = transport.RegisterStrategy(new Snapshots(limits))` |
| Bind an outgoing notification after connection | `let offers = sender.bind_snapshot::<Position>(options)?` | `bindDelivery(Position, Snapshots, options)` | `BindDelivery<Snapshots, SnapshotOptions>(Position.MessageType, options)` |
| Offer a value | `offers.offer(&position)` | `offerDelivery(position)` | `OfferDelivery(position)` |
| Mark the channel's pending keys for delivery | `offers.flush()` | `flushDelivery()` | `FlushDelivery()` |
| Remove a pending value | `offers.invalidate(id)` | `invalidateDelivery(Position, id)` | `InvalidateDelivery(Position.MessageType, id)` |
| Read strategy counters | `transport.delivery_stats::<Snapshots>()` | `getDeliveryStats(Snapshots)` | `snapshots.GetStats()` |

Transport depends on the delivery contracts and ordered planner. To use the snapshot policy,
add `duplex-client-strategy-snapshot` or `duplex-provider-strategy-snapshot` in Rust,
`@typeport/duplex-client-strategy-snapshot` or `@typeport/duplex-provider-strategy-snapshot` in TypeScript, or
`Typeport.Duplex.Client.Strategy.Snapshot` or `Typeport.Duplex.Provider.Strategy.Snapshot` in .NET. For example, with a
connected TypeScript provider channel:

```ts
import { ProviderSnapshots, Snapshots } from '@typeport/duplex-provider-strategy-snapshot';

const limits = { keys: 256, bytes: 128 * 1024, updateBytes: 512 };
transport.registerStrategy(new Snapshots(limits));

const positions = ProviderSnapshots.bind(channel, Position, { limits, maxAge: 200, interval: 50 });

positions.offer(new Position({ id: entity.id, x: entity.x, y: entity.y }));
```

The binding also has `invalidate(id)` and `flush()`, and belongs to the current connection. The channel methods in the
table do the same for any registered strategy.

In Rust, import `SnapshotExt` from the crate of the sending role. `channel.sender()` returns a `ClientSender` or
`ProviderSender` for the current connection:

```rust
use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotLimits, SnapshotOptions};

let limits = SnapshotLimits { keys: 256, bytes: 128 * 1024, update_bytes: 512 };
let sender = channel.sender()?;
sender.register_snapshots(limits)?;
let offers = sender.bind_snapshot::<Position>(SnapshotOptions {
    limits,
    interval: Some(Duration::from_millis(50)),
    max_age: Duration::from_millis(200),
})?;
offers.offer(&Position { id: entity.id, x: entity.x, y: entity.y })?;
```

`sender()` fails with `Unavailable` until the channel is connected. A sender and its offers belong to that
connection. Once it ends, their operations return an error, even if a later connection reuses its ID. Call
`channel.sender()` again and bind again after each reconnect. Only notifications that the local peer sends and that are
declared `snapshot by` can be bound; other types do not compile. A sender or `Offers` keeps the channel open like a
`Channel` clone, so drop it when it is no longer needed.

Register each strategy once on a transport with a persistent driver. Rebind on every connection.
Rust and TypeScript require a session without protocol migration. Rust snapshot encoding requires
a `BinaryWriter` codec. Supply positive limits at both levels; each binding must fit
the transport limits. `updateBytes` includes the frame header. `bytes` must be below
16 MiB. Durations are milliseconds in TypeScript and .NET and `Duration` in Rust.
Omit the interval for manual flushing. See [snapshot semantics](SPEC.md#keyed-snapshots)
for replacement, expiry, congestion and shutdown behavior.

If a game sends both positions and large ordered messages each frame, offer independent
positions first. Both use the same transport budget. An ordered message admitted just
below 16 MiB can use all the space that became available, leaving no room for a new
position on every frame. Once the writer starts selecting an eligible position, later
ordered messages cannot move ahead of it. Invalidate the key before sending an ordered
event that depends on the position or removes the entity.

### Custom delivery strategies

Register one instance per strategy type per transport. A connected channel can bind
each `snapshot by` notification to one of those strategies. The strategy receives
metadata and handles; the writer retains the encoded frames. Ordered sends, requests
and streams always use the ordered planner. See the [strategy contract](../../docs/duplex-flow-control.md#strategy-contract)
and the first-value examples in [Rust](rs/duplex-channel/tests/support/strategy.rs),
[TypeScript](ts/duplex-transport/test/support/first-value.ts) and [.NET](dotnet/duplex-provider/tests/Support/FirstValue.cs).

In Rust, call `register_strategy(strategy)` on the transport, channel or sender. Bind and offer through the sender, with
the `Sender` and `Delivery` traits of `duplex-client-strategy` or `duplex-provider-strategy` in scope:

```rust
use duplex_client_strategy::{Delivery, Sender};

let sender = channel.sender()?;
sender.register_strategy(FirstValue::default())?;
sender.bind_delivery::<Position, FirstValue>(max_frame_bytes)?;
sender.offer(&position)?;
sender.flush_delivery()?;
```

## Rust crates (`rs/`)

| Crate | Contents |
|---|---|
| [`duplex-protocol`](rs/duplex-protocol) | The parser, checks, versions and generation plan of protocol definitions |
| [`duplex-core`](rs/duplex-core) | Protocol, peer and message descriptors, versions, error codes, capabilities and wire values; no runtime |
| [`duplex-transport`](rs/duplex-transport) | Hubs, `Transport`, the `Driver` contract, framing, dispatch, bounded output and security |
| [`duplex-channel`](rs/duplex-channel) | The shared `Channel`: sessions, routing, exchanges, streams and health checks; `HandlerThread` behind the `handler` feature |
| [`duplex-client`](rs/duplex-client) | `Client` builder, `ClientChannel` and `ClientSender`: `Open` retries, `Ack` verification, and refusal classification |
| [`duplex-provider`](rs/duplex-provider) | `Provider` builder, `ProviderChannel` and `ProviderSender`: version negotiation, `PendingConnection` handshake decisions, and major-version `Migration` registration |
| [`duplex-client-driver-stream`](rs/duplex-client-driver-stream), [`duplex-provider-driver-stream`](rs/duplex-provider-driver-stream) | Byte streams: TCP, standard input and output, and custom streams |
| [`duplex-client-driver-http`](rs/duplex-client-driver-http), [`duplex-provider-driver-http`](rs/duplex-provider-driver-http) | HTTP: a client for Tokio and browsers (Fetch), and a Tokio server |
| [`duplex-client-driver-websocket`](rs/duplex-client-driver-websocket), [`duplex-provider-driver-websocket`](rs/duplex-provider-driver-websocket) | WebSocket: a client for Tokio and browsers, and a Tokio server |
| [`duplex-client-driver-worker`](rs/duplex-client-driver-worker), [`duplex-provider-driver-worker`](rs/duplex-provider-driver-worker) | Workers: child processes, WebAssembly workers, native ports, and transport pairs on one thread |
| [`duplex-transport-stream`](rs/duplex-transport-stream), [`duplex-transport-http`](rs/duplex-transport-http), [`duplex-transport-websocket`](rs/duplex-transport-websocket), [`duplex-transport-worker`](rs/duplex-transport-worker) | What the two role drivers of a transport share; applications depend on the role drivers |
| [`duplex-relay`](rs/duplex-relay), [`duplex-local-messaging`](rs/duplex-local-messaging) | `Relay`, which forwards a channel's batches without decoding messages, and the `Port` pairs it forwards to |
| [`duplex-strategy`](rs/duplex-strategy) | Ordered frame views and delivery policy contracts |
| [`duplex-strategy-batch`](rs/duplex-strategy-batch), [`duplex-strategy-snapshot`](rs/duplex-strategy-snapshot) | The ordered planner (bundle order, channel shares and fragment ranges), and the replacement, expiry and flush policy for keyed updates |
| [`duplex-client-strategy`](rs/duplex-client-strategy), [`duplex-provider-strategy`](rs/duplex-provider-strategy) | The typed sender contract of each role for custom strategies |
| [`duplex-client-strategy-batch`](rs/duplex-client-strategy-batch), [`duplex-provider-strategy-batch`](rs/duplex-provider-strategy-batch) | Bundle and urgency of ordinary and prompt sends; included in the role crates |
| [`duplex-client-strategy-snapshot`](rs/duplex-client-strategy-snapshot), [`duplex-provider-strategy-snapshot`](rs/duplex-provider-strategy-snapshot) | Optional typed offers for keyed updates |
| [`duplex-event-log`](rs/duplex-event-log), [`duplex-metrics-transport`](rs/duplex-metrics-transport), [`duplex-metrics-channel`](rs/duplex-metrics-channel) | Optional [monitoring](#monitoring) |
| [`duplex-rs`](rs/duplex-rs), [`duplex-ts`](rs/duplex-ts), [`duplex-cs`](rs/duplex-cs) | The Rust, TypeScript and C# bindings of a protocol |
| [`duplex-scheduler`](rs/duplex-scheduler) | Clocks, sleeps, deferred callbacks and timers for Tokio, browsers and manual test runtimes |
| [`duplex-tokio`](rs/duplex-tokio) | What the Tokio drivers share: `WorkerPool` (worker-thread hubs), read backpressure, and `LocalThread`/`LocalCaller`, which run closures from any thread on a thread whose `LocalSet` owns `!Send` state such as a transport |
| [`duplex-provider-tokio`](rs/duplex-provider-tokio) | Accept retries and the dispatch of accepted TCP sockets to a `WorkerPool` |
| [`duplex-test-support`](rs/duplex-test-support) | Test helpers, published for the tests of other projects: an in-memory driver, a manual clock and scheduler, a frame codec, generated-file checks (`OutputFolder`, `UPDATE_TS`, `UPDATE_CS`, `UPDATE_RS`, `UPDATE_GREYSCRIPT`) and the fixture protocols; the helpers that read fixture files work inside this repository alone |

### Role builders

Construct a `duplex_client::Client` or `duplex_provider::Provider` on a `Transport`, then register routers and migrations
before attaching. `connect` and `open` return a `ClientChannel` or a `ConnectError`; `listen` returns a `ProviderChannel` or
a `ListenError`. Both channel types dereference to the shared `duplex_channel::Channel`:

```rust
let owner = ProviderStream::prepare_tcp(socket, StreamOptions::default())?;
let mut provider = duplex_provider::Provider::<Calculator, _>::new(owner.transport(), ChannelOptions::default());
let sender = provider.weak_channel();
ConfirmedDivision(sender).attach(&mut provider);
Upgrade.attach(&mut provider);
let calculator = provider.listen()?;
let transport = owner.start()?;
```

```rust
let owner = ClientStream::connect(address, StreamOptions::default()).await?;
let mut client = duplex_client::Client::<User, _>::new(owner.transport(), ChannelOptions::default());
user_router.attach(&mut client);
let user = client.connect()?;
let transport = owner.start()?;
```

- `Client::connect(self)` opens protocols with `Open = ()` (including `Ack`-only handshakes); `Client::open(self, &value)`
  encodes a declared opening payload before attachment.
- `Provider::handle_connect` is available only on protocols implementing `DeclaredHandshake`. `Provider::migrate`
  registers consecutive major conversions in any order; `listen()` validates the chain before attaching.
- Call `builder.weak_channel()` when a router sends back on its own channel and upgrade the `WeakChannel` inside
  handlers so the endpoint keeps no strong reference to itself. Dropping an unused builder creates no endpoint.
- A channel does not expose its transport or driver. Keep the `Transport` that `start()` returns for `driver()`,
  `delivery_stats()` and `close_all()`. `Channel::drain()` and `Channel::queued_bytes()` cover the transport and all of
  its channels.
- Dropping the last `Channel` clone initiates `Close` (`ClosedChannel`) while the transport retains the endpoint until
  that `Close` commits or the transport ends. Exchange handles, timers and drivers hold `Weak` references; each handle
  releases only its own share on drop (dropping an unused responder rejects with `DroppedMessage`, and dropping a waiting
  write releases its waker and grant). See [Rust borrows and drops](../../docs/duplex-flow-control.md#rust-borrows-and-drops)
  for internal borrow, unwind and teardown rules.

### Startup order

1. **Prepare.** The driver crate returns a `PreparedTransport`, which reads and submits nothing yet. For an HTTP client, pass
   `HttpDriver::new(options)?` to `Transport::prepare(driver, TransportOptions::default())`.
2. **Register.** Attach every initial client, provider and relay to `owner.transport()`. A successful `connect`, `open` or
   `listen` means that the channel is attached; the handshake follows after the start.
3. **Start.** `owner.start()?` installs the driver's input and returns the running `Transport`. Dropping the owner before
   this ends the transport and its channels with `ClosedChannel`.

Channels can also be added to a running transport. Servers (`Server::serve_tcp`, `HttpServer::bind`,
`WebSocketServer::serve_tcp`) take a callback for step 2, start the transport when it returns and retain its result until
the connection ends.

A driver's type sets the roles its transport accepts. `cargo build` rejects a channel of another role; `cargo check` does
not report it. To run both roles on one connection, pass `Mixed::new(ClientStream, ProviderStream)` to `StreamDriver::prepare_tcp`. Use `ClientWebSocket` and
`ProviderWebSocket` for WebSocket, `ClientWorker` and `ProviderWorker` for ports, and `ClientProcess` and
`ProviderProcess` for child processes. HTTP connections carry one role.

### Process and browser workers

Both worker driver crates export the same `process` module. Choose the crate by the **local channel role**, and the
feature by the **side of the process**: `host` starts the child, `child` is the child. Either side can be the client.
Here the host is the client:

```rust
use duplex_client_driver_worker::process::{ClientProcess, Command};

let process = Command::new("calculator").prepare(ClientProcess)?;
let user = Client::<User, _>::new(process.transport(), ChannelOptions::default()).connect()?;
let process = process.start()?;
```

`prepare` starts the child, but its transport stays idle until `start`. The child registers its channels in the callback
of `serve`, which then starts the transport and runs the returned future:

```rust
use duplex_provider_driver_worker::process::{ProviderProcess, Worker};

fn main() -> ExitCode {
    Worker::new().serve(ProviderProcess, |transport| {
        let mut provider = Provider::<Calculator, _>::new(transport, ChannelOptions::default());
        CalculatorRouter.attach(&mut provider);
        provider.listen().map(|calculator| async move {
            calculator.close_event().await;
            Ok(())
        })
    })
}
```

In browsers, `WorkerHost::connect` registers the host's channels in its callback, transfers the ports and starts the
transport. In the worker, call `WorkerBootstrap::accept` or `listen` during module initialization. Its callback claims
every port with `claim_main` or `claim_channel` and registers the channels; the ports start after it returns.

### Driver features

No driver enables a feature by default: a program enables the side or the transport it uses. The features of the two
worker crates are the same.

| Crate | Feature | Contents |
|---|---|---|
| `duplex-client-driver-stream`, `duplex-provider-driver-stream` | `stdio` | `prepare_stdio`, and `prepare_reserved_stdio`, which points the process's standard output at standard error so that stray prints can't break the transport |
| `duplex-client-driver-worker`, `duplex-provider-driver-worker` | `host` | The side that starts a child process: `process::{Command, Process, ProcessThread}` |
| | `child` | The side that is the child process: `process::{Worker, PanicPolicy}` |
| | `local` | `MemoryPair`: two transports on one thread, without Tokio |
| | `port` | `PortDriver` and `prepare_port`, for a `duplex-local-messaging` port on Tokio |
| | `web` | `PostMessageDriver` and `prepare_message_port`, for a `postMessage` port in WebAssembly |
| | `worker` | Worker startup in WebAssembly: `WorkerHost`, `WorkerBootstrap`, `WorkerScope`, `WorkerListener`, `EventLoop`; includes `web` |
| Every client and provider driver | `security` | Noise-secured transports |
| `duplex-channel` | `handler` | `HandlerThread`, which runs blocking handlers on their own thread |

TCP, HTTP and WebSocket need no feature.

On clean EOF between records, `StreamDriver` calls `WeakTransport::handle_end_of_stream()`. The transport stops
accepting traffic immediately. A local channel that already received a matching `Close` dispatches earlier complete
notifications and replies on ordinary hub turns. Keep polling the runtime until
`transport.driver().disconnect_event()` resolves.
Report a truncated record or a read error as a disconnect instead.

### Relay ports and writer completion

`duplex_relay::Relay` forwards a channel between a transport and a `duplex_local_messaging::Port`. Pass the local role to
`Relay::spawn_channel(&transport, channel, role, spawn)` or `Relay::try_spawn_channel(&transport, channel, role, spawn)`;
the relay derives the remote role from it. For a typed peer, `Relay::spawn::<P>(&transport, spawn)` uses the peer's channel
and local role, and also checks the protocol's capabilities and security. The other end of the port can run channels
through `ClientWorker::prepare_port` or `ProviderWorker::prepare_port`.

The `try_` functions check the transport before calling `spawn` and return a `RelayError`: `Disconnected(reason)`,
`UntrackedDriver`, `UnsupportedRole`, `MissingCapabilities`, `Insecure` or `DuplicateEndpoint`. A `Relay` is a future: poll
it while the transport runs and during shutdown. Use `transport.drain().await` before stopping the runtime if pending
writes must finish.

When bridging two ports, run one forwarding loop per direction:

```rust
while let Some(batch) = source.receive_pending().await {
    destination.send(batch.bytes()).await?;
    destination.flush().await?;
    batch.acknowledge();
}
```

`receive()` acknowledges immediately and is intended for final consumers. A bridge
that acknowledges before `flush()` lets the source send another batch while the
destination is still writing.

Under congestion, a sender waits or gets `Overload`, and a relay pauses its source until the destination has written the
batch. Neither stores a backlog of refused writes. `Channel::send` returns `Overload`, stream writers such as `send_all`
wait, and `PortSender::send` waits for the previous batch's acknowledgement.

Custom Rust drivers implement `duplex_transport::Driver`. `start(&self, receiver: WeakTransport<Self>)` installs the input
once the driver can accept a synchronous reply. `submit(&self, batch: OutboundRecord, sequence: u64) -> Submission` takes
one record, and `const COMPLETION: CompletionMode` declares how it completes:

- `CompletionMode::Tracked` drivers (`StreamDriver`, `PortDriver`, `MemoryDriver`, `PostMessageDriver`, the native
  `WebSocketDriver`) return `Submission::Complete` for synchronous completion or `Submission::Pending` and later call
  `WeakTransport::complete_write(sequence)` once with the matching transport-local sequence number (or disconnect). Only
  tracked drivers support `Transport::drain()` and relays.
- `CompletionMode::Untracked` drivers (`HttpDriver`, the browser `WebSocketDriver`) return `Submission::Untracked` on handoff.
- In either mode, `Submission::Failed(code)` ends the transport with that reason. Use it for overload, a closed
  driver or a failed queue handoff. None of these identifies a failed write.
- Tracked drivers that can identify failed writes set `const REPORTS_WRITE_FAILURES: bool = true`. Call
  `WeakTransport::fail_write(sequence, FailureCategory::Write)` during `submit` or after returning `Pending`.
  This ends the transport with `ConnectionLoss`; a subsequent return value or disconnect has no effect.
  Use `FailureCategory::Flush` for a flush error and `handle_disconnect()` for peer closure. Only an explicit
  `Write` report for the current sequence increments `submission_failures`.
- `PortDriver` aborts its read and write tasks on drop and upgrades a `WeakTransport` on write completion so dropping
  the last transport owner terminates unacknowledged port writes cleanly.

See the [completion contract](SPEC.md#driver-completion) for sequencing and disconnect rules.

### Monitoring

After the transport ends, `transport.end_reason()` returns the error code. `transport.end_details()` also
includes the failure category when available. Both return `None` while the transport is running.

To collect metrics or events, import the options and reader traits from the corresponding crate:

| Crate | Enable | Read |
|---|---|---|
| `duplex-event-log` | `TransportOptions::new().with_logging(level, capacity)?` | `transport.take_log_reader()` |
| `duplex-metrics-transport` | `TransportOptions::new().with_metrics()` | `transport.metrics()` |
| `duplex-metrics-channel` | `ChannelOptions::default().with_metrics()` | `channel.metrics()` |

`LogReader::end_details()` and `TransportMetrics::end_details` retain the same transport details.
`ChannelMetrics::close_reason` records why the individual channel closed.

## TypeScript packages (`ts/`)

Install `@typeport/duplex-core`, `@typeport/duplex-transport` and `@typeport/duplex-channel` with the roles the
application uses: `@typeport/duplex-client`, `@typeport/duplex-provider` or both. Each role has its own stream, HTTP,
WebSocket and worker driver, such as `@typeport/duplex-client-driver-stream`. Security, relays, snapshots, metrics and
the event log are optional packages. See [ts/README.md](ts/README.md).

## .NET projects (`dotnet/`)

Reference `Typeport.Duplex.Client`, `Typeport.Duplex.Provider` or both. They share `Typeport.Duplex.Channel`,
`Typeport.Duplex.Transport` and `Typeport.Duplex.Core`. Each role has its own stream, HTTP, WebSocket and worker driver,
such as `Typeport.Duplex.Client.Driver.Stream`. Security, snapshots, metrics and the event log are optional packages. Every
library also has a `.Sources` package for projects that compile it into their own assembly, such as Unity plugins. See
[dotnet/README.md](dotnet/README.md).

## Definitions and conformance

| Folder | Contents |
|---|---|
| [`core/`](core) | The schema of batches and frames, which every runtime generates its frame types from |
| [`fixtures/`](fixtures) | Conformance protocols and schemas, [binary encodings](fixtures/binary.json) and [batch traces](fixtures/batches.json) |
| [`scenarios/`](scenarios) | Executable channel scenarios that the Rust, TypeScript and C# runners replay |
| [`schema/`](schema) | JSON schemas of `binary.json` and the scenario files |

Each turn in `batches.json` sends zero-filled notifications, then flushes once. The channel number
is also the message type. A zero connection means no alias. Each expected batch lists hexadecimal
segments and counts of zero bytes in wire order. All three runtimes replay `common`; Rust and
TypeScript also replay `bundles`.

[Delivery turns](fixtures/delivery.json) use a three-key manual binding. Offer each
`[key, value]` pair in order, send any `prompt` event, request `flush` if set, then
offer `afterFlush` pairs before running the scheduler. `expected` lists the values
received in that turn. A new key offered after a flush waits for the next flush.

## Tests and generated files

From the repository root:

```sh
cargo nextest run -p duplex-core -p duplex-transport -p duplex-channel -p duplex-client -p duplex-provider
pnpm --filter '@typeport/duplex-*' test
dotnet test --project libs/duplex/dotnet/duplex-core/tests/Typeport.Duplex.Core.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-transport/tests/Typeport.Duplex.Transport.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-channel/tests/Typeport.Duplex.Channel.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-client/tests/Typeport.Duplex.Client.Tests.csproj
dotnet test --project libs/duplex/dotnet/duplex-provider/tests/Typeport.Duplex.Provider.Tests.csproj
make generate
```
