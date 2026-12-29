# Duplex

Duplex carries typed messages, requests and streams over a shared connection. [Define a protocol](../../docs/protocols.md), [generate bindings](../../docs/generation.md) for each local role, then attach its channels to a transport.

[Rust](#rust) · [TypeScript](ts/README.md) · [.NET](dotnet/README.md) · [Flow control](../../docs/duplex-flow-control.md) · [Specification](SPEC.md)

## Connections and limits

Typeport 1.0 uses [Duplex core 2.0](core/CHANGELOG.md). Upgrade both peers and regenerate their bindings together. Core 2.0 can pack several stream items into one frame. Each item still consumes one credit.

The client sends `Open`. The provider accepts with `Ack` or refuses. Either peer can initiate the messages its protocol declares. A client channel serves one connection; create another to reconnect. A provider can listen again after a session ends.

Negotiation selects the client's application protocol major and the older minor. Rust, TypeScript and .NET providers can serve older application majors through [migrations](../../docs/protocols.md#migrations). Both peers must still use the same Duplex core major. A message introduced after the selected minor is dropped for notifications and fails with `UnsupportedVersion` for requests.

| Per-channel limit | Default | Rust `limits` | TypeScript `limits` | .NET `ChannelOptions` |
|---|---:|---|---|---|
| Before `Ack` | 2,048 | `queued_items` | `queuedItems` | `MaxQueue` |
| Pending calls | 16,384 | `pending_items` | `pendingItems` | `MaxPending` |
| Incoming messages | 16,384 | `incoming_items` | `readyItems` | `MaxIncoming` |
| Active responses | 8,192 | `active_responses` | `activeResponses` | `MaxActive` |

Channel options override the protocol flavour, then driver and core defaults. The default frame limit is 64 MiB. [Client-sent messages](../../docs/protocols.md#requirements-and-limits) also default to a 64 KiB definition limit. Providers validate incoming client values even when the sender disables validation. Invalid requests receive `Invalid` with a `Violation`; invalid notifications are dropped.

Configure [health checks](SPEC.md#health-checks) on both peers. Defaults: check every 5 seconds, mark unhealthy after the third missed check and close with `Timeout` after the fourth. Incoming activity resets the count.

## Rust

Use the [generated module's dependencies](../../docs/generation.md#rust), `duplex-client` or `duplex-provider`, and a [driver for that role](#driver-features).

### Startup order

1. Prepare one transport per connection. Keep its `PreparedTransport` owner.
2. Register handlers, hooks and migrations. Attach initial channels and relays to `owner.transport()`.
3. Call `owner.start()?` to enable I/O. Dropping an unstarted owner closes attached channels with `ClosedChannel`. Additional channels can attach after startup.

With the calculator major 1 bindings, a TCP provider can handle `Add` directly:

```rust
use duplex_channel::ChannelOptions;
use duplex_provider::Provider;
use duplex_provider_driver_stream::{ProviderStream, StreamOptions};

let owner = ProviderStream::prepare_tcp(socket, StreamOptions::default())?;
let provider = Provider::<Calculator, _>::new(owner.transport(), ChannelOptions::default());
provider.handle(|add: Add, response, _| {
    response.respond(add.a + add.b);
});
let calculator = provider.listen()?;
let transport = owner.start()?;
```

On the client, attachment succeeds before the handshake. Calls made during the handshake wait for `Ack`.

```rust
use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_stream::{ClientStream, StreamOptions};

let owner = ClientStream::connect(address, StreamOptions::default()).await?;
let user = Client::<User, _>::new(owner.transport(), ChannelOptions::default()).connect()?;
let transport = owner.start()?;
let sum = user.send(&Add { a: 20, b: 22 })?.await?;
```

- Use `connect()` for `Open = ()`, including an `ack`-only handshake. Otherwise use `open(&payload)`. Providers use `handle_connect` for declared handshakes. `migrate` and `migrate_per_connection` accept major conversions (including direct multi-major jumps and custom `MigrationBuilder` adapters) in any order; `listen()` validates that every path reaches the provider's major without cycles.
- For a handler that calls back on its channel, capture `builder.weak_channel()` and upgrade it inside the handler. See the [provider](rs/duplex-provider-driver-stream/examples/tcp-provider.rs) and [client](rs/duplex-client-driver-stream/examples/tcp-user.rs) examples.
- Server callbacks register channels before startup. Return handles to keep them alive. Keep the running `Transport` for `driver()`, `delivery_stats()` and `close_all()`. `Channel::drain()` covers all channels. `Channel::queued_bytes()` counts only bytes queued by the shared driver.
- Dropping the last channel handle starts a graceful `Close`. Dropping an unused responder rejects with `DroppedMessage`. Keep polling a waiting write or drop it to release its reserved turn. For streams, `send_all` waits for credit and capacity.

### Driver features

Choose `duplex-client-driver-` or `duplex-provider-driver-` plus the suffix below. Drivers enable no features by default. `security` enables [Noise](SPEC.md#security) on every driver.

| Suffix | Setup |
|---|---|
| `stream` | TCP and custom byte streams. Enable `stdio` for `prepare_stdio` or `prepare_reserved_stdio` (redirects ordinary stdout to stderr). |
| `http` | [Client](rs/duplex-client-driver-http/) and [provider](rs/duplex-provider-driver-http/): match `LongPoll`, `EventStream` or `ByteStream`. See the [receive cursor rule](../../docs/duplex-flow-control.md#http-receive-cursor). |
| `websocket` | [Tokio or browser client](rs/duplex-client-driver-websocket/) and [Tokio provider](rs/duplex-provider-driver-websocket/). |
| `worker` | `local` for `MemoryPair`, `port` for Tokio ports, `web` for WebAssembly message ports, `worker` for worker startup including `web`. |
| `worker` processes | `host` starts the process; `child` serves it. Either side can be the client. |

Use `cargo build` to catch incompatible driver roles; `cargo check` skips this check. For both roles on TCP pass `ClientProviderPair::new(ClientStream, ProviderStream)` to `StreamDriver::prepare_tcp`. Use the corresponding WebSocket, worker or process attachments for those transports. HTTP has one role. For blocking handlers enable `handler` on `duplex-channel` and use `HandlerThread`.

For child processes, `Command::new(program).prepare(ClientProcess)?` starts the child. Attach channels before `start()`. The child registers its channels in `Worker::new().serve(ProviderProcess, setup)`. For [WebAssembly workers](rs/duplex-transport-worker/README.md#worker-startup), install `WorkerBootstrap::accept` or `listen` at module initialization and claim every transferred port during setup.

### Relay ports and writer completion

`duplex_relay::Relay::try_spawn::<P>(&transport, spawn)` checks the peer's role, capabilities and security before passing a port to `spawn`. For an untyped route use `try_spawn_channel(&transport, channel_id, local_role, spawn)`. Poll the relay future through shutdown. Attach the other end with `ClientWorker::prepare_port` or `ProviderWorker::prepare_port`.

Run one loop per direction when bridging ports:

```rust
while let Some(batch) = source.take_pending().await {
    destination.send(batch.bytes()).await?;
    destination.flush().await?;
    batch.acknowledge();
}
```

`receive()` acknowledges immediately and suits a final consumer. Dropping an unacknowledged batch closes that direction. A full destination pauses the relay. Only tracked drivers support relays and `transport.drain().await`. Keep the transport alive through drain. At clean stream EOF let the runtime run until `transport.driver().await_disconnect()` resolves.

Custom [drivers](rs/duplex-transport/src/driver/contract.rs) install `WeakTransport` in `start` and declare `COMPLETION`. Follow the [submission contract](SPEC.md#driver-completion). Call `resume_writes()` for capacity and `complete_write(sequence)` for a pending record. Drivers reporting every write failure set `REPORTS_WRITE_FAILURES` and call `fail_write` with the current sequence and `FailureCategory::Write` or `Flush`. Only `Write` increments `submission_failures`.

## Delivery

Ordinary sends preserve every accepted event in order. `send_prompt`, `sendPrompt` and `SendPrompt` request an earlier flush. When full, a producer waits or gets `Overload`; Duplex keeps no refused writes for retry. [Flow control](../../docs/duplex-flow-control.md) covers the shared 16 MiB threshold.

Use snapshots for independent values such as the latest position per entity. Declare `snapshot by` on a required `u32` key without a default, as in [Tracking](../../tests/duplex/fixtures/tracking/model.protocol). Only explicit submissions replace pending values. The receiver gets ordinary notifications.

Register one strategy per type on a persistent transport. Bind an outgoing notification after `Ack` and rebind after every reconnect. The negotiated minor must include the notification. Migrated sessions cannot bind snapshots. Rust requires a `BinaryWriter` codec.

These client examples use `Tracking`'s `Position`. For a provider use `duplex-provider-strategy-snapshot`, `@typeport/duplex-provider-strategy-snapshot` or `Typeport.Duplex.Provider.Strategy.Snapshot` and a notification it sends.

```rust
use duplex_client_strategy_snapshot::{SnapshotExt, SnapshotLimits, SnapshotOptions};
use std::time::Duration;

let sender = observer.sender()?;
let limits = SnapshotLimits { keys: 256, bytes: 131072, update_bytes: 512 };
sender.register_snapshots(limits)?;
let positions = sender.bind_snapshot::<Position>(SnapshotOptions {
    limits,
    interval: Some(Duration::from_millis(50)),
    max_age: Duration::from_millis(200),
})?;
positions.submit(&Position { entity_id: 7, text: "moving".into() })?;
```

`sender()` returns `Unavailable` before connection. Senders and snapshot bindings retain a channel handle and belong to one session, even when a later session reuses its numeric ID.

```ts
import { ClientSnapshotBinder, SnapshotStrategy } from '@typeport/duplex-client-strategy-snapshot';

const limits = { keys: 256, bytes: 131072, updateBytes: 512 };
transport.registerStrategy(new SnapshotStrategy(limits));
const positions = ClientSnapshotBinder.bind(observer, Position, { limits, interval: 50, maxAge: 200 });
positions.submit(new Position({ entityId: 7, text: 'moving' }));
```

```csharp
using Typeport.Duplex.Client.Strategy.Snapshot;
using Typeport.Duplex.Strategy;

var limits = new SnapshotLimits(256, 131072, 512);
var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
var positions = ClientSnapshotBinder.Bind<Position>(
    observer, Position.MessageType, new SnapshotOptions(limits, maxAge: 200, interval: 50));
positions.Submit(new Position(7, "moving"));
```

- Use positive limits. Binding limits must fit transport limits; the per-update size includes framing and must fit the byte limit, which must be below 16 MiB. TypeScript and .NET use milliseconds.
- Omit the interval for manual delivery. `flush()` (`Flush()` in C#) marks all current keys on the channel eligible. Replacing a key preserves its position and eligibility and refreshes its expiry. A refused submission leaves the previous unexpired value intact.
- Invalidate a pending key with `invalidate(id)` or `Invalidate(id)` before a dependent event or entity removal. Once selected, the frame is ordered. See [snapshot ordering and expiry](SPEC.md#keyed-snapshots).

### Custom delivery strategies

Each transport uses `BatchStrategy` for ordered sends by default. To change how it groups channels, divides the byte budget and schedules flushes, pass a factory at preparation time: `TransportOptions::with_ordered_strategy` in Rust, `TransportOptions.orderedStrategy` in TypeScript or `new TransportOptions(orderedStrategy: factory)` in .NET. The transport stores the frames and enforces ordering and capacity.

For keyed notifications, implement the [delivery strategy contract](../../docs/duplex-flow-control.md#strategy-contract). The first-value policies in [Rust](rs/duplex-channel/tests/support/strategy.rs), [TypeScript](ts/duplex-test-support/src/harness/first-value.ts) and [.NET](dotnet/duplex-provider/tests/Support/FirstValue.cs) use handles to select stored frames. Rust extensions use `Sender` and `Delivery` from `duplex-client-strategy` or `duplex-provider-strategy`:

```rust
sender.register_strategy(FirstValue::default())?;
sender.bind_delivery::<Position, FirstValue>(max_frame_bytes)?;
sender.submit(&position)?;
sender.flush_delivery()?;
```

## Monitoring

Rust exposes `transport.end_reason()` and `end_details()` after shutdown. Optional crates `duplex-event-log`, `duplex-metrics-transport` and `duplex-metrics-channel` collect events and counters. For tracing and metrics use [OpenTelemetry](../../docs/monitoring.md): `duplex-opentelemetry`, `@typeport/duplex-opentelemetry` or `Typeport.Duplex.OpenTelemetry`. The application supplies the parent context. Duplex sends no trace context on the wire.

## Conformance

The [wire schema](core/), [scenarios](../../tests/duplex/scenarios/) and [JSON schemas](../../tests/duplex/schema/) accompany the [shared fixtures](../../tests/duplex/fixtures/). All runtimes check binary values and common batch traces. Rust and TypeScript also check bundle traces. [Delivery traces](../../tests/duplex/fixtures/delivery.json) submit values, send any prompt event, optionally flush, then submit `afterFlush` values before running the scheduler. New keys after a flush wait for the next one.

From the repository root, `make generate` updates checked-in bindings. `make test-rust`, `make test-ts` and `make test-cs` run the workspace suites. See [benchmarks](../../bench/README.md).
