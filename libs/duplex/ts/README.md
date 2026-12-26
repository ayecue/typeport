# TypeScript packages

This folder contains the TypeScript runtime of Duplex: the shared descriptors, transport and channel, the client and provider roles, their drivers, and optional security, delivery, relay and monitoring packages. Protocol syntax and compatibility rules are defined in [`docs/protocols.md`](../../../docs/protocols.md); runtime behavior is normative in [`libs/duplex/SPEC.md`](../SPEC.md).

## Packages

Applications that create channels need the three shared packages, at least one role and a driver for that role.

| Shared package                                    | Purpose                                                                                                               |
| ------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| [`@typeport/duplex-core`](duplex-core/)           | Protocol and message descriptors, `Role`, `ErrorCode`, `Capabilities`, versions and wire types under `/wire`          |
| [`@typeport/duplex-transport`](duplex-transport/) | `Transport`, the `Driver`, `Receiver` and `Scheduler` contracts, `ChannelError`, `Bundle`, and the security contracts |
| [`@typeport/duplex-channel`](duplex-channel/)     | `Channel`, connection states, message `Router`, streams, `ChannelOptions` and payload codecs                          |

| Client                                                                          | Provider                                                                            | Purpose                                                                                                                                                    |
| ------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`@typeport/duplex-client`](duplex-client/)                                     | [`@typeport/duplex-provider`](duplex-provider/)                                     | `ClientChannel` with `VersionRefusal`; `ProviderChannel` with `OpenHandler`, `OpenDenial` and `Migration`                                                  |
| [`@typeport/duplex-client-driver-stream`](duplex-client-driver-stream/)         | [`@typeport/duplex-provider-driver-stream`](duplex-provider-driver-stream/)         | `ClientStreamDriver` and `ProviderStreamDriver` for TCP, TLS, standard input/output and other Node streams                                                 |
| [`@typeport/duplex-client-driver-http`](duplex-client-driver-http/)             | [`@typeport/duplex-provider-driver-http`](duplex-provider-driver-http/)             | `HttpDriver` for browsers and Node; `HttpServer` and `HttpHandler` for Node                                                                                |
| [`@typeport/duplex-client-driver-websocket`](duplex-client-driver-websocket/)   | [`@typeport/duplex-provider-driver-websocket`](duplex-provider-driver-websocket/)   | `WebSocketConnector` for browsers and Node; `WebSocketListener` and `WebSocketProvider` for Node                                                           |
| [`@typeport/duplex-client-driver-worker`](duplex-client-driver-worker/)         | [`@typeport/duplex-provider-driver-worker`](duplex-provider-driver-worker/)         | `ClientWorkerDriver` and `ProviderWorkerDriver` for message ports and workers; `ClientProcess` and `ProviderProcess` for child processes, under `/process` |
| [`@typeport/duplex-client-strategy-snapshot`](duplex-client-strategy-snapshot/) | [`@typeport/duplex-provider-strategy-snapshot`](duplex-provider-strategy-snapshot/) | Optional [keyed snapshots](../README.md#delivery): `ClientSnapshots`, `ProviderSnapshots` and `Snapshots`                                                  |

| Optional package                                                                                                                 | Purpose                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| [`@typeport/duplex-security`](duplex-security/)                                                                                  | `Security`: Noise handshake, encrypted batches, Ed25519 identities and signed batches, for Node and browsers |
| [`@typeport/duplex-relay`](duplex-relay/)                                                                                        | `Relay`, which forwards a channel's batches to a `MessagePort` without decoding messages                     |
| [`@typeport/duplex-event-log`](duplex-event-log/)                                                                                | Bounded log of transport and channel events                                                                  |
| [`@typeport/duplex-metrics-transport`](duplex-metrics-transport/), [`@typeport/duplex-metrics-channel`](duplex-metrics-channel/) | Counters and snapshots per transport and per channel                                                         |

The remaining packages are dependencies of those above. Install one directly only to extend it:

| Package                                                                                                                                                                                | Purpose                                                                             |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| [`@typeport/duplex-strategy`](duplex-strategy/)                                                                                                                                        | Contracts for [custom delivery strategies](../README.md#custom-delivery-strategies) |
| [`@typeport/duplex-strategy-batch`](duplex-strategy-batch/), [`@typeport/duplex-strategy-snapshot`](duplex-strategy-snapshot/)                                                         | The ordered `BatchPlanner` and the role-neutral snapshot policy                     |
| [`@typeport/duplex-client-strategy`](duplex-client-strategy/), [`@typeport/duplex-provider-strategy`](duplex-provider-strategy/)                                                       | Typed senders of each role                                                          |
| [`@typeport/duplex-client-strategy-batch`](duplex-client-strategy-batch/), [`@typeport/duplex-provider-strategy-batch`](duplex-provider-strategy-batch/)                               | The ordered send policy of each role                                                |
| [`@typeport/duplex-transport-stream`](duplex-transport-stream/), [`-http`](duplex-transport-http/), [`-websocket`](duplex-transport-websocket/), [`-worker`](duplex-transport-worker/) | What the two role drivers of a transport share                                      |
| [`@typeport/duplex-local-messaging`](duplex-local-messaging/)                                                                                                                          | Receipts and disconnect messages of local ports                                     |
| [`@typeport/emitter`](emitter/), [`@typeport/handle-error`](handle-error/)                                                                                                             | Callback lists and error reporting                                                  |

For example, a TCP client with generated bindings installs:

```sh
npm install @typeport/duplex-core @typeport/duplex-transport @typeport/duplex-channel \
  @typeport/duplex-client @typeport/duplex-client-driver-stream \
  @typeport/typedef-core @typeport/typecast-binary
```

The shared packages are peer dependencies, so that every package uses the same instance of them. To use a worker driver's `/process` entry point, install its optional peer `@typeport/duplex-transport-stream`. A client doesn't install provider negotiation, opening handlers or migrations, and only `@typeport/duplex-security` depends on cryptography packages.

The packages belong to the repository's pnpm workspace, with `presets` at the root, `@typeport/typedef-core` in [`libs/typedef/ts`](../../typedef/ts/), and the `@typeport/typecast-*` packages in [`libs/typecast/ts`](../../typecast/ts/). From the repository root, run:

```sh
pnpm install
pnpm test        # Vitest in every package
pnpm typecheck
pnpm build       # dist/ in every package
```

Packages import each other's sources through the `source` export condition, so tests and typechecks do not require a build. Vitest obtains external folders from `inject(name)` using [`config.ts`](config.ts).

## Generated modules

Define a protocol once in a [definition folder](../../../docs/protocols.md). `typeport generate ts` ([`docs/generation.md`](../../../docs/generation.md)) writes one ES module per role from a selected major using the `duplex-ts` crate: `calculator.client.ts` or `calculator.provider.ts` declares the protocol, its types and codecs, and that peer's router and channel. A project that serves both peers generates both; each module declares its own classes and imports `GENERATED_CODE_1_0` from `@typeport/duplex-core`, `@typeport/duplex-transport`, `@typeport/duplex-channel` and its role package as a runtime contract check. Migration adapters do the same with the provider package. See [the version marker](../../../docs/generation.md#the-version-marker). If a protocol names a peer `Client` or `Provider`, the generator preserves the peer's public `ClientChannel`/`ProviderChannel` names and aliases the imported runtime bases. Both Rust and TypeScript consume the same resolved plan and verify the shared [conformance fixtures](../fixtures/binary.json).

A generated module contains:

| Declaration   | API                                                                                                                                                                                                                                                                                      |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Struct        | A class constructed from its fields, such as `new Step({ name, result })`, with a getter per field                                                                                                                                                                                       |
| Union         | An abstract base class and one class per variant in its namespace, such as `new Output.Print({ ... })`; use `instanceof` to discriminate variants                                                                                                                                        |
| Enum          | A numeric TypeScript `enum`                                                                                                                                                                                                                                                              |
| Binary codecs | `value.write(writer)` and `Type.read(reader)` for structs, unions, and messages                                                                                                                                                                                                          |
| Message       | A `Message<Sender, Fields, Exchange>` subclass with static `id`, `since`, and `sender`. The exchange is `ValueResponse<R, F>`, `StreamResponse<Start, End, Item, F>`, or `StreamExchange<End, Item, Response>`. Notifications omit it. Message classes read and write exchange segments. |
| Peer enum     | Protocol peers with their role numbers, such as `CalculationPeer.User = 0` and `CalculationPeer.Calculator = 1`                                                                                                                                                                          |
| Protocol      | Channel name and `channelId`, versions, fingerprints, deprecation status, peers, messages by receiver, capabilities, and optional handshake                                                                                                                                              |
| Router        | A `Router` subclass (when the local peer handles inbound messages) with a `handle<Message>` method per message; unhandled calls continue through `next()`                                                                                                                                |
| Channel       | A `ClientChannel` or `ProviderChannel` subclass constructed over an explicit `Transport`, with typed `ClientOptions` or `ProviderOptions`                                                                                                                                                |

All 64-bit integers use `bigint`; other numbers use `number`, and bytes use `Uint8Array`.

### Channels and streams

A driver prepares a transport and returns its owner. Attach the channels to `owner.transport`, then call `owner.start()`. Nothing is read or sent before that, so the first message finds every channel attached. Pass initial `routers`, `openHandlers` and `migrations` in the constructor options:

```ts
import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { Add, UserChannel } from './calculator.client.js';

const owner = ClientStreamDriver.dial({ host: '127.0.0.1', port: 8080 });
const user = new UserChannel(owner.transport, { routers: [userRouter], healthCheck: false });

owner.start();

const sum = await user.send(new Add({ a: 1n, b: 2n }));
```

`owner.dispose()` ends the transport and releases its driver, whether or not it has started. More channels can be attached to a running transport. For a driver that you construct yourself, such as `HttpDriver` or a custom one, call `Transport.prepare(driver, options)` from `@typeport/duplex-transport`; the examples below use this form.

A role driver accepts channels of its own role. To carry both roles on one connection, see [Using both roles on one transport](#using-both-roles-on-one-transport).

- Client channels require `{ open }` in `ClientOptions` when the protocol declares an opening payload (for example, `new MemberChannel(transport, { open: new Credentials({ user, token }) })`). Protocols with an `ack`-only handshake or no handshake omit `open`.
- Role-incompatible options (`openHandlers` or `migrations` on a client, `open` on a provider, or `openHandlers` on a provider without a declared handshake) are forbidden both by the TypeScript option types and by runtime `TypeError` checks.
- `.use(...routers)` appends additional message routers after construction. It rejects any object carrying `routeOpen` with a `TypeError`; provider `openHandlers` and `migrations` are fixed at construction for the channel's lifetime.

`channel.send(message)` returns a value based on the message exchange (`sendPrompt` requests an earlier flush of ordered traffic):

| Exchange                        | Return value                                                                                            |
| ------------------------------- | ------------------------------------------------------------------------------------------------------- |
| Notification                    | `void`                                                                                                  |
| Single response                 | `Promise<Response>`                                                                                     |
| Streamed response               | `ResponseStream`, with `start()`, async iteration over items, and `end()`                               |
| Message with an outgoing stream | `{ stream, response }`; use `stream.send(item)`, `stream.sendAll(items)`, and `await stream.end(value)` |

```ts
const response = user.send(new Count({ to: 3 }));
const phase = await response.start();
for await (const item of response) console.log(item);
const total = await response.end();
```

For a large single response, return `context.respondWith(() => buildResult())` from the handler. Duplex waits for transport capacity before calling the synchronous builder. A value constructed earlier remains in memory while its exchange waits to write.

For a streamed response handler, `ResponseWriter` (passed to the generated `handle<Message>` method and available on `RouteContext.responseWriter`) provides `start`, `send`, `sendAll`, and `finish`. Call `start` before sending items when the response declares a start payload, and return the response end from the handler. For an incoming message stream, iterate `IncomingStream` (`RouteContext.incomingStream`) and call `end()` for its end value.

At most 4,096 items may wait for receiver credit in a TypeScript stream outbox. Beyond that, `send` rejects as `Overload`; await each `send` or use `sendAll`. The core credit, timeout, cancellation, and limit rules are in [`SPEC.md`](../SPEC.md#messages-and-streams).

Pass `{ signal, bundle }` as `SendOptions` to cancel a message or assign it to a batching bundle. A request handler observes cancellation through `RouteContext.signal`. Queued messages wait for connection establishment and use the negotiated minor.

`IncomingStream`, `ResponseStream`, `StreamWriter`, `ResponseWriter`, and `RouteContext` are TypeScript interfaces. Use `import type` for them. The channel creates the stream handles and passes the route context to the handler.

### Opening, state, and errors

Connection state is a read-only discriminated union (`ClientState<Ack, Refusal>` from `@typeport/duplex-client` or `ProviderState` from `@typeport/duplex-provider`) narrowed by `state.kind` using `ConnectionStateKind` (`Init`, `Active`, `Failure`, `End`):

- `ConnectionStateKind.Init` (`ConnectionInit`): exposes `id`.
- `ConnectionStateKind.Active` (`ConnectionActive<Ack>`): exposes `id`, `openId`, `version`, `ack`, and `deprecation`.
- `ConnectionStateKind.Failure` (`ConnectionFailure<Refusal>`, on clients alone): exposes `reason`, typed `refusal` (`RefusalOf<P> | undefined`), and optional `versionRefusal` (`VersionRefusal` with `provider`, `client`, `providerMajors`, `subject`, `conflict`, `isProviderUpdate`, and `toString()`).
- `ConnectionStateKind.End` (`ConnectionEnd`): exposes `reason`.

```ts
import { ConnectionStateKind } from '@typeport/duplex-channel';

if (user.state.kind === ConnectionStateKind.Failure) {
  if (user.state.versionRefusal !== undefined) console.error(user.state.versionRefusal.toString());
  else console.error(user.state.reason, user.state.refusal);
}
```

- `subscribeOpen`, `subscribeAck`, `subscribeClose`, and a client's `subscribeFailure` run their hooks when the corresponding state is entered; `subscribeHealth` reports health changes.
- State and health changes have separate queues. If a state listener triggers another state change, the remaining listeners finish before the next state is published. Superseded open or active states are skipped. Closing inside a provider's `subscribeClose` listener publishes both distinct close reasons in order and suppresses relistening. The endpoint stays attached to the transport until its last `Close` commits or the transport disconnects; see [TypeScript flows and state](../../../docs/duplex-flow-control.md#typescript-flows-and-state) for flow and teardown ownership.
- A channel starts one task after its transport is ready, so hooks registered immediately after construction observe the first state. A throwing hook does not stop the channel or other hooks.
- `closeEvent` resolves with the channel's final `ErrorCode`.
- A client channel opens one connection and closes permanently on refusal, timeout, or close; reconnecting constructs a new client channel on a transport. A provider channel listens again after a session ends, until `channel.close(reason)` or a transport disconnect.

Protocols without a declared handshake accept compatible clients automatically. On a provider with a declared handshake, pass one or more `OpenHandler<Open, Ack>` objects in `{ openHandlers }`. Each handler implements `routeOpen(open, next)`: return the acknowledgement payload (or a `Promise` for it), delegate with `next()`, or throw `OpenDenial.create(refusal)` to send a typed refusal. Exhausting the chain refuses with `ErrorCode.UnhandledMessage`; any other error that isn't a `ChannelError` refuses with `ErrorCode.HandlerFailure`:

```ts
import { OpenDenial, type OpenHandler } from '@typeport/duplex-provider';
import { Transport } from '@typeport/duplex-transport';
import { Credentials, Denial, ServiceChannel, Session } from './login.provider.js';

const authenticate: OpenHandler<Credentials, Session> = {
  routeOpen(open) {
    if (open.token !== expectedToken) throw OpenDenial.create(Denial.WrongToken);
    return new Session({ greeting: `Welcome, ${open.user}` });
  }
};

const owner = Transport.prepare(driver);
const service = new ServiceChannel(owner.transport, {
  openHandlers: [authenticate],
  routers: [directory]
});

owner.start();
```

Response errors are `ChannelError` values from `@typeport/duplex-transport`:

| `ChannelErrorKind` | Meaning                                                                                             |
| ------------------ | --------------------------------------------------------------------------------------------------- |
| `Failure`          | Declared failure in `failure`; handlers create it with `ChannelError.fail(failure)`                 |
| `Rejection`        | Protocol rejection with an `ErrorCode`                                                              |
| `ChannelEnd`       | Connection or channel termination with an `ErrorCode`                                               |
| `Unavailable`      | The negotiated version cannot carry the value or message, or the driver lacks a required capability |
| `Invalid`          | Validation failed with a `Violation`                                                                |

### Transports, options, and relays

`ChannelOptions` controls health checks (`healthCheck`), default `bundle`, `limits` (`queuedItems: 2048`, `pendingItems: 16_384`, `activeResponses: 8192`, `readyItems: 16_384`), `streamWindow`, `maxMessage` (default 64 MiB), `skipValidation`, and `codec`. Use `{ bundle: Bundle.createWithKey(1) }` to assign a channel or message to a batching bundle.

Each driver can have one active `Transport`; preparing a second one over the same driver throws a `TypeError`. Channels sharing a connection share its `Transport`. Pass `{ scheduler }` in `TransportOptions` to replace the default `RuntimeScheduler` (clock, timers, microtask `defer`, and `scheduleNextTurn`) in tests or custom runtimes. All transports in a realm share an internal hub that schedules inbound handling and outbound writes according to the [runtime specification](../SPEC.md#runtime).

Use `await owner.transport.drain(signal)` before closing the underlying stream or worker port. The optional `AbortSignal` cancels that wait while other callers and pending writes continue.

`Relay.attach(transport, channelId, localRole, bundle?)` from [`@typeport/duplex-relay`](duplex-relay/README.md) connects a channel in another worker. It returns `{ port, close(reason) }`. Transfer the `MessagePort` to the worker and attach the channel there with that role's worker driver:

```ts
// On the thread that owns the connection:
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Relay } from '@typeport/duplex-relay';

const channelId = 3311066957; // Calculation.channelId in the generated client module
const relay = Relay.attach(upstream, channelId, Role.Client);

worker.postMessage(relay.port, [relay.port]);
// Later, to end only this channel's connection:
relay.close(ErrorCode.ClosedChannel);

// In the worker, with the transferred port:
import { ClientWorkerDriver } from '@typeport/duplex-client-driver-worker';
import { UserChannel } from './calculator.client.js';

const owner = ClientWorkerDriver.adopt(port);
const user = new UserChannel(owner.transport);

owner.start();
```

A relay needs only the channel ID and the role of the channel in the worker, so its host doesn't have to install a role package. It has at most one batch in flight in each direction and keeps no backlog. While the worker hasn't acknowledged a batch, the relay pauses reads of the source transport, which delays every channel on it. Both ends must support batch receipts, so upgrade them together. The [specification](../SPEC.md#runtime) defines how a relay closes.

`Relay` and `drain` require a driver with [write completion](../SPEC.md#driver-completion) (`WriteCompletion.Tracked`): streams, worker ports, and WebSockets of the `ws` package. HTTP and browser WebSockets are untracked and carry ordinary channels only.

To restart channels on the same port, keep its transport and attach each new channel to it. Adoption reserves the port immediately. Dispose an unstarted owner to release the port silently. To replace a running transport, close its channels, resume any paused reads and `await owner.transport.drain()`. A secured transport keeps the port until it ends.

### Using both roles on one transport

A connection can carry client and provider channels of different protocols. Grant the second role with `additionalAttachments`; the other side must attach the opposite roles:

```ts
import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';

const owner = ClientStreamDriver.dial({
  host: '127.0.0.1',
  port: 8080,
  additionalAttachments: [providerStreamAttachment]
});
```

The stream and worker drivers accept this option, with `clientStreamAttachment`, `providerStreamAttachment`, `clientWorkerAttachment` and `providerWorkerAttachment`.

### Migrations

With `migrations = true`, `typeport generate ts` writes older major provider modules and consecutive-major migration base classes (such as `calculator.v1.provider.migration.ts`, extending `Migration` from `@typeport/duplex-provider`). For client targets, `migrations = true` emits only the older client modules and omits migration adapters. Identical segments have default rewrites; override abstract methods for incompatible segments.

Pass migrations at provider construction via `{ migrations }`:

```ts
import { Transport } from '@typeport/duplex-transport';
import { CalculatorChannel } from './calculator.v2.provider.js';

const owner = Transport.prepare(driver);
// Upgrade extends CalculationMigration1 and implements its required rewrites.
const calculator = new CalculatorChannel(owner.transport, {
  routers: [calculatorRouter],
  migrations: [new Upgrade()]
});

owner.start();
```

The provider validates the complete migration chain at construction: matching channel name and ID, provider role, consecutive majors, identical intermediate protocol descriptors, no duplicates or gaps, and a final descriptor matching the listener's own. Steps for multi-major paths (`1 -> 2 -> 3`) may be passed in any order. The provider then serves older majors through the path defined in [`docs/protocols.md`](../../../docs/protocols.md#migrations).

### Tags

Generated declarations expose definition tags without affecting their binary layout:

| Definition item                           | TypeScript metadata                                    |
| ----------------------------------------- | ------------------------------------------------------ |
| Protocol, message, struct, union, or enum | Static `tags`; enum tags are in the enum's namespace   |
| Fields of a message, struct, or variant   | Static `fields`, each `{ name, property, type, tags }` |
| Union variant                             | The variant class's `fields` and `tags`                |
| Enum member                               | The enum namespace's `members`                         |

Use `Tag.find`, `Tag.findAll`, and `FieldMetadata.findByTag` from `@typeport/typedef-core` to query this metadata. Tag declaration rules are canonical in [`docs/protocols.md`](../../../docs/protocols.md#tags).

## Security

Transport encryption lives in `@typeport/duplex-security`, the only package that depends on cryptography libraries (`@noble/*`). Pass a `Security` factory in `TransportOptions` to enable the Noise handshake, encrypted batches, Ed25519 identities, and optional signed batches:

```ts
import { Security, SecurityRole } from '@typeport/duplex-security';
import { Transport } from '@typeport/duplex-transport';

const security = new Security({
  role: SecurityRole.Initiator,
  identity: clientSecretKey,
  verify: Security.createPinnedKeyVerifier([providerPublicKey]),
  signBatches: true
});

const owner = Transport.prepare(driver, { security });
```

The driver methods that prepare a transport take the same options as `transport`, for example `ClientStreamDriver.dial({ host, port, transport: { security } })`.

- `identity` is a 32-byte Ed25519 secret; `Security.derivePublicKey(secret)` derives the public key that peers verify.
- Omit `verify` for an encrypted transport without peer authentication (`level: 'encrypted'`); supply `verify` for `level: 'authenticated'`.
- Both peers must agree on `signBatches`. One `Security` instance can serve multiple transports.
- Endpoint attachment checks the protocol's required security level and batch-signing requirement before routing. A failed security initialization, handshake failure, or under-secured transport closes with `ErrorCode.Insecure` and never falls back to plaintext. Custom security implementations can implement `SecurityFactory` and `RecordSecurity` from `@typeport/duplex-transport`. See [`SPEC.md`](../SPEC.md#security).

## Monitoring

Each collector is optional. Select transport metrics and logging when creating a transport, and channel metrics when attaching each channel. Reusing the same options creates independent readers. Omit a collector's import and option to leave it out of the application. Calls, close events and `user.health` work with all three omitted.

```ts
import { Transport } from '@typeport/duplex-transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics, getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { UserChannel } from './calculator.client.js';

const owner = Transport.prepare(driver, {
  metrics: collectTransportMetrics,
  logging: createEventLog({ level: 'information', capacity: 64 })
});
const user = new UserChannel(owner.transport, { routers: [userRouter], metrics: collectChannelMetrics });

const transportMetrics = getTransportMetrics(owner.transport);
const channelMetrics = getChannelMetrics(user);
const logReader = takeLogReader(owner.transport);

owner.start();

const snapshot = transportMetrics?.read();
const channelSnapshot = channelMetrics?.read(); // or readDetailed() to scan waitingForCredit
const events = logReader?.read(16) ?? [];
```

- **Metrics**: `MetricsReader.read()` returns a `TransportMetrics` snapshot with cumulative record, byte, routing and pressure counters plus current occupancy. `recordsCompleted` is available only on tracked drivers. `submissionFailures` requires a driver that reports write failures. `driverBytesLastObserved` reuses the latest admission check. `ChannelMetricsReader.read()` takes constant time; use `readDetailed()` to scan active exchanges for writers waiting for credit. Both lookup functions return `undefined` for unselected instances.
- **Logging**: `createEventLog()` defaults to `level: 'warning'` (`'information' | 'warning'`) and `capacity: 64` (integer `1..1024`). The transport log includes channel events even when both metrics options are omitted. `takeLogReader(transport)` transfers the single reader once; subsequent calls return `undefined`. Each eviction increments `lostEvents`. Events contain scalar lifecycle details, reasons and failure categories (`'read' | 'write' | 'flush' | 'framing' | 'security'`) without payloads, keys or stack traces.
- **Teardown and ownership**: readers retain bounded data and weak references to live sources. At `state: 'ending'` the readers preserve pre-cleanup gauges and the first reason (`endReason` or `closeReason`). Counters and events can still change until disconnects finish. At `state: 'ended'` the snapshot is final. `logReader.endDetails` remains available even if the configured level excluded the end event. If the owner is collected without an observed end, `state` becomes `'detached'` and `logReader.isDetached` becomes `true`.
- **Delayed export**: for bounded periodic sampling and export from a worker thread, see [`duplex-channel/examples/monitoring/`](duplex-channel/examples/monitoring/).

## Workers

### Hosting a worker

`connect` of a worker driver creates a `MessageChannel` for the worker, calls each factory with the transport over it, transfers the ports, and starts. `ports` hands over further ports, such as those of relays:

```ts
import { Role } from '@typeport/duplex-core';
import { ProviderWorkerDriver } from '@typeport/duplex-provider-driver-worker';
import { Relay } from '@typeport/duplex-relay';
import { Calculation } from './calculator.client.js';
import { PageChannel } from './io.provider.js';

const relay = Relay.attach(upstream, Calculation.channelId, Role.Client);
const host = ProviderWorkerDriver.connect(
  new Worker(url, { type: 'module' }),
  { io: (transport) => new PageChannel(transport, { routers: [new OutputRouter(render)] }) },
  { ports: [{ channelId: Calculation.channelId, port: relay.port, owner: relay }] }
);

host.channels.io.subscribeHealth((health) => showHealth(health));
host.closeEvent.then((reason) => showFailure(reason));
```

- Use the driver of the role that the host's channels have. Each factory returns a channel, or any object with `close(reason?)`. `host.transport` can carry channels outside the factory table.
- With an `owner`, the host closes the relay together with the worker, and closes the port if the setup fails.
- `host.close()` closes the channels and owners with `ClosedChannel` and terminates the worker. An uncaught worker error closes them with `Panic`, and the exit of a Node worker thread with `ConnectionLoss`. `closeEvent` resolves with the reason.
- `host.open()` returns another main port to the same worker, for a second host.
- The other options are `transport` (`TransportOptions`, for example monitoring) and `additionalAttachments`.

### Inside the worker

`WorkerBootstrap` receives the transferred ports. The setup claims each port for the roles its channels have in the worker and attaches those channels. It must be synchronous and claim every port, including the main one:

```ts
import { clientWorkerAttachment, WorkerBootstrap } from '@typeport/duplex-client-driver-worker';
import { Calculation, UserChannel } from './calculator.client.js';
import { ScriptChannel } from './io.client.js';

const scope = await WorkerBootstrap.accept(self, (ports) => ({
  script: new ScriptChannel(ports.claimMain([clientWorkerAttachment])),
  user: new UserChannel(ports.claimChannel(Calculation, [clientWorkerAttachment]))
}));

scope.handles.user.subscribeAck(() => run(scope.handles));
```

Install the listener while the worker's module runs, before its first `await`. `WorkerBootstrap.listen(self, { setup, handleScope, handleError })` accepts several hosts and returns a function that stops listening. Use `scope.findTransport(protocolOrChannelId)` to attach further channels: it returns the transport of a claimed port, or the main transport. `scope.findPortTransport` returns `undefined` instead. `scope.dispose()` ends all of them.

`LocalWorker` runs the worker's code on the current thread: pass it to `connect`, and its `scope` to `WorkerBootstrap`. Rust WebAssembly workers use the same port protocol.

### Child processes

The `/process` entry point of the worker drivers runs a channel over the standard streams of a child process:

```ts
import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';

const child = ClientProcess.spawn({ program: 'node', args: ['calculator.js'] });
const user = new UserChannel(child.transport);

child.start();
// ...
const exit = await child.stop();
```

`stop(grace)` closes the channels, ends the child's input, and kills the child if it still runs after `grace` milliseconds (default 5000). The child serves its parent with `ProviderProcess.serve((transport) => { ... })`, which sends `console` output to standard error because standard output carries the records.

## Connecting and listening

### TCP and other streams

| Method                                                                                          | Transport                                                                   |
| ----------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| `ClientStreamDriver.dial({ host, port, signal?, tls? })`                                        | A new TCP connection, or TLS with `tls`. It connects when the owner starts. |
| `ProviderStreamDriver.listen(options)`                                                          | One transport per accepted TCP connection                                   |
| `ProviderStreamDriver.accept(socket)`                                                           | A socket that your own server accepted                                      |
| `adoptTcp(socket)`, `adopt(input, output)`, `adoptChild(child)`, `adoptStdio()` of both drivers | Streams that already exist                                                  |

`listen` attaches the channels of each connection in `configure`, which returns a scope to dispose when the connection ends:

```ts
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { CalculatorChannel } from './calculator.provider.js';

const listener = await ProviderStreamDriver.listen({
  host: '127.0.0.1',
  port: 8080,
  maxConnections: 1000,
  backlog: 511,
  idleTimeoutMs: 0,
  configure(transport) {
    const channel = new CalculatorChannel(transport, { routers: [new Calculator()] });

    return { dispose: () => channel.close() };
  },
  onError: console.error
});
```

`listener.address` is the bound address and `listener.dispose()` ends the listener with all its connections. `signal` cancels `listen` until the port is bound. `idleTimeoutMs: 0` disables the inactivity timeout.

The `owned` option decides who closes the streams at the end of the transport:

| Streams                              | Default         | At the end of the transport                           |
| ------------------------------------ | --------------- | ----------------------------------------------------- |
| `dial` and `listen`                  | Always owned    | The driver destroys the socket                        |
| `accept`                             | Owned           | The driver destroys the socket, unless `owned: false` |
| `adopt`, `adoptTcp` and `adoptChild` | Borrowed        | The streams stay open, unless `owned: true`           |
| `adoptStdio`                         | Always borrowed | Standard input and output stay open                   |

Borrowed streams can be used again once their pending writes have finished; until then, another adoption throws. Their input stays paused, so unread bytes wait for the next reader. For `adoptChild`, ownership covers the pipes and never the process.

### HTTP

```ts
import { HttpDriver } from '@typeport/duplex-client-driver-http';
import { HttpServer } from '@typeport/duplex-provider-driver-http';
import { Transport } from '@typeport/duplex-transport';
import { UserChannel } from './calculator.client.js';
import { CalculatorChannel } from './calculator.provider.js';

const server = await HttpServer.listen(
  {
    downstream: 'events',
    configure(transport) {
      new CalculatorChannel(transport, { routers: [new Calculator()] });
    }
  },
  { port: 8080 }
);

const owner = Transport.prepare(new HttpDriver({ url: 'http://127.0.0.1:8080/duplex', downstream: 'events' }));
const user = new UserChannel(owner.transport);

owner.start();
```

`downstream` is `'long-poll'`, `'events'` (server-sent events) or `'stream'` (a binary body) and must match on both sides. `HttpServer` speaks HTTP/1.1. To use an existing HTTP or HTTPS server, pass requests to `handle` of an `HttpHandler`. Set `allowOrigin` to admit pages of another origin.

### WebSocket

```ts
import { WebSocketConnector } from '@typeport/duplex-client-driver-websocket';
import { WebSocketListener } from '@typeport/duplex-provider-driver-websocket';
import { UserChannel } from './calculator.client.js';
import { CalculatorChannel } from './calculator.provider.js';

const listener = new WebSocketListener({
  path: '/duplex',
  origin: 'https://example.com',
  maxConnections: 1000,
  maxPayload: 16 * 1024 * 1024,
  maxPendingBytes: 16 * 1024 * 1024,
  configure(transport) {
    const channel = new CalculatorChannel(transport, { routers: [new Calculator()] });

    return { dispose: () => channel.close() };
  }
});

await listener.listen(8080, '127.0.0.1');

const owner = WebSocketConnector.connect({ url: 'ws://127.0.0.1:8080/duplex' });
const user = new UserChannel(owner.transport);

owner.start();
```

Transport options go in `transport` of the same options object, for example `connect({ url, transport: { security } })`. This also applies to `WebSocketListener` and to both `adopt(socket, options)` methods. A transport option in any other place throws a `TypeError`, so that a misplaced `security` can't leave a connection unencrypted.

The listener refuses browser pages of other origins; `origin: '*'` admits all of them. Errors of connections go to `onError`, or to `handleError` of `@typeport/handle-error` without it. For an existing HTTP server, register `listener.handleUpgrade` for its `upgrade` event. `WebSocketProvider.adopt` takes an open socket that `ws` accepted. Both provider APIs require `maxPayload` and `maxPendingBytes`. On Node, pass the `WebSocket` class of the `ws` package to `connect` for write completion and to stop reading from the socket while reads are paused; the global `WebSocket` supports neither.

## Drivers and backpressure

When a transport can't write, the sender waits or gets `Overload`:

- Stream items, responses and other writes that can wait do so until there is capacity.
- `send` throws or rejects with `ErrorCode.Overload`. The transport doesn't keep the refused message, so retry it or drop it.
- A relay pauses reads of its source.

The rest of this section is for authors of custom drivers. A driver extends `Driver` from `@typeport/duplex-transport`. `open(receiver)` starts input and returns a function that stops it. A driver without `setIdle` can open when the first route attaches to a running transport and reopen after an idle period. The optional `dispose()` releases resources even if the driver never opened.

`Driver.submit(batch, sequence)` hands ownership of an encoded batch to the driver and returns a `Submission`:

- `WriteCompletion.Untracked` drivers return `Submission.UNTRACKED` after handoff.
- `WriteCompletion.Tracked` drivers return `Submission.COMPLETE` for a synchronous completion or `Submission.PENDING` when completion will finish later. After returning `Submission.PENDING`, call `receiver.completeWrite(sequence)` once on success or `receiver.handleDisconnect(reason?, failureCategory?)` on failure.
- Return `Submission.fail(reason)` for a refusal or a closed peer. For a failed write, return `Submission.fail(reason, 'write')` synchronously or call `receiver.handleDisconnect(reason, 'write')` if the write fails after `Submission.PENDING`.

Override `reportsSubmissionFailures` to return `true` if the driver reports every failed write. This enables the `submissionFailures` counter when metrics are on. The transport also counts exceptions thrown directly by `submit` for these drivers. With the default `false`, the counter is `undefined` even when the driver supplies a failure category.

To signal temporary pressure, return `false` from `isWritable` and call `receiver.resumeWrites()` when capacity returns. If earlier records limit the size of the next one, report `recordCapacity`: a record above `available` waits, and one above `limit` goes to `submit`, which should refuse it with `ErrorCode.Overload`. A failed submission ends the transport.

The transport and the drivers bound output and input as follows:

- **Shared 16 MiB write budget**: ordered output, `driver.getQueuedBytes()` and pending strategy bytes share 16 MiB. The transport waits for a pending write to complete or, when `driver.notifiesCapacity` is `true`, for `receiver.resumeWrites()`. Otherwise it checks capacity every 10 ms.
- **Read pauses**: when more than 4,096 received items are ready, the transport calls `driver.pause()`, and `driver.resume()` once fewer than 1,024 remain. While reads are paused and output lacks capacity, a unary request at the head of the queue that hasn't started is rejected with `ErrorCode.Overload`, so that the transport can't deadlock.
- **Streams** (tracked): a write completes in the Node stream's final write callback. The driver reports `writableLength` as queued bytes and pauses reads.
- **Worker ports** (tracked): the driver transfers one batch at a time and is writable again when the peer's receipt arrives. It holds back its own receipts while reads are paused.
- **WebSocket** (tracked with `ws`, untracked with the global `WebSocket`): a batch waits while it would raise `bufferedAmount` above `maxPendingBytes`. A batch that is larger than `maxPendingBytes` by itself ends the transport with `ErrorCode.Overload`, as does a received message above `maxPayload`. Both limits default to 16 MiB on the client. The global `WebSocket` cannot pause, so each incoming message goes straight to the transport and the channel's incoming limit still applies. `ws` stops reading but may finish decoding messages from the current read. The driver holds up to 1,024 of those messages with at most `maxPayload` bytes in total until reads resume. Exceeding either bound ends the transport with `ErrorCode.Overload`.
- **HTTP client** (untracked): queues batches for the next POST. A batch whose size including its length prefix exceeds `maxPostBytes` (default 16 MiB) ends the transport with `ErrorCode.Overload`.
- **HTTP provider** (untracked): retains records until the client acknowledges them, up to `maxBacklog` (default 16 MiB), and waits for an acknowledgement when they fill it.

### Receiving batches over Node streams

The stream drivers normally call `Receiver.receive(batch)`. A receiver can also implement `receiveReusable(batch)` for batches assembled across reads. The driver calls one method per batch. Return `true` only if no code will read those bytes again. The transport can release a batch of fragments once the message assembler has copied them. The transport retains the batch if any endpoint needs the original bytes, an endpoint lacks `receiveReusable`, or the session is secure. See [record storage](../../../docs/codecs.md#streams-of-records) for the reuse limit.

At EOF between complete records the driver calls `Receiver.handleEndOfStream()` if implemented. The transport stops accepting traffic immediately. Local channels that already received a matching `Close` dispatch earlier complete notifications and replies on ordinary hub turns. A partial record, read error or receiver without this callback uses `handleDisconnect()` instead.

### Batching writes

Send independent requests on the same connection before awaiting their responses. For example, given a bounded set of `Add` requests, `await Promise.all(requests.map((request) => user.send(request)))` lets their frames share a batch. Choose a concurrency limit that fits the channel's `limits.pendingItems` and the application's latency budget. Requests on different sockets always require separate writes.

The Node stream driver schedules stream segments and credit updates after the current promise continuations (`process.nextTick`). This lets a response end share a write with its last items, and lets a reader that consumes several items at once send its credit updates together. The receiver still grants credit at half the window. A full batch or channel close flushes immediately. A continuous chain of awaited writes also flushes after 1,024 further writes while the callback is pending.

Custom drivers can implement `Driver.deferStreamFlush(flush)` to run `flush` once after the current promise jobs. The transport calls this hook from a deferred task. Drivers that omit it keep the standard microtask scheduling.

### Serving TCP connections on multiple Node processes

Use [Node's cluster module](https://nodejs.org/api/cluster.html) to share a listening port. Call `listen` in each worker:

```ts
import cluster from 'node:cluster';
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { CalculatorChannel } from './calculator.provider.js';

if (cluster.isPrimary) {
  for (let i = 0; i < 2; i++) cluster.fork();
} else {
  await ProviderStreamDriver.listen({
    host: '127.0.0.1',
    port: 8080,
    maxConnections: 1000,
    backlog: 511,
    idleTimeoutMs: 0,
    configure(transport) {
      const channel = new CalculatorChannel(transport, { routers: [new Calculator()] });

      return { dispose: () => channel.close() };
    },
    onError: console.error
  });
}
```

`maxConnections` applies to each worker.

Each worker has its own hub, memory, and event loop. It decodes and handles a connection's messages in order without copying decoded values between processes. Application state shared by multiple clients needs explicit coordination across workers. Node distributes new connections without migrating existing connections. If bulk traffic needs to be isolated from latency-sensitive requests, use separate listener processes and direct each class of traffic to its own port.

## Measuring request latency

Run `pnpm --filter @typeport/duplex-channel bench:tcp` to measure requests over TCP loopback on Node. Tinybench warms up and measures each phase separately on an established connection. Times start at the first send. `submit` ends when all sends have returned, `complete` when all responses have arrived. `first small reply` tracks the first 32-byte request in a burst, including when a 1 MiB request precedes it. Each iteration waits for all outstanding replies before the next one starts. Node histograms report median and p95 times in microseconds. Compare runs on an idle machine.

### Multiple TCP clients

The [client benchmark](duplex-channel/bench/clients/run.ts) starts a new server for each case. Each TCP connection has its own transport. By default a single thread runs the server's Duplex handlers. Separate Node processes drive the connections:

```sh
pnpm --filter @typeport/duplex-channel bench:clients node
cargo build --release -p duplex-provider-driver-stream --example clients --features security
pnpm --filter @typeport/duplex-channel bench:clients rust
```

For a comparison across all three servers, use the same generated `Log` and `Progress` notifications. Each client waits for `Progress` before sending another `Log`. The .NET provider supports only these cases in this harness. Its stream driver also uses a reader thread per socket. Use `ENCRYPTION=noise` for encrypted traffic. The .NET TLS benchmark uses its own certificate and runs separately.

```sh
dotnet build libs/duplex/dotnet/duplex-bench -c Release
pnpm --filter @typeport/duplex-channel bench:clients node notify-10 notify-500
pnpm --filter @typeport/duplex-channel bench:clients rust notify-10 notify-500
pnpm --filter @typeport/duplex-channel bench:clients dotnet notify-10 notify-500
```

Append case names to select a subset, for example `node small-10 large paused`. Run on an idle machine with `ps` available and enough file descriptors for the server sockets. Each group uses up to `WORKERS` processes (default 5), with one outstanding operation per connection by default. After every client finishes a one-second Tinybench warmup, the workers share a start time. Throughput and fairness count replies completed during `DURATION_MS` (default 3000). Latency also includes the last in-flight operations once they finish. A slower response postpones the next send, so throughput measures this closed-loop workload.

| Case                                                        | Load on the server                                                                                                                                                                                                                                     |
| ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `small-1`, `small-10`, `small-50`, `small-100`, `small-500` | Each client repeats a `Confirm` request with a 32-byte question.                                                                                                                                                                                       |
| `notify-1`, `notify-10`, `notify-100`, `notify-500`         | Each client sends `Log("a short log line")` and checks that the reply reports `Phase.Active`. These are the default cases for `dotnet`; select them explicitly for `node` or `rust`.                                                                   |
| `large`, `borrowed`                                         | Ten small clients plus one repeating a 4 MiB question. `borrowed` uses the Rust server's `handle_ref` for all eleven clients.                                                                                                                          |
| `paced`, `paced-utf8`                                       | Same as `large`, with one 4 MiB question scheduled every 40 ms (100 MiB/s). Missed sends are skipped. `paced` uses ASCII; `paced-utf8` uses two-byte `é` characters followed by `x?` for the same encoded length.                                      |
| `paused`                                                    | Ten small clients plus one that stops reading while the server sends three 3 MiB `Log` notifications. The benchmark checks the driver's write queue during the pause and verifies delivery after the reader resumes.                                   |
| `streams`, `send-all`, `mixed`                              | Ten clients read `Count` responses of 256 items. `send-all` uses `sendAll` or `send_all` in place of individual sends. `mixed` adds two readers that wait 5 ms after every 16 items except the last group. Clients check item order and the final sum. |
| `churn`                                                     | Ten small clients plus one that connects, sends a request, disconnects, and waits 10 ms before reconnecting.                                                                                                                                           |

`Confirm` goes from the calculator to the user, so the TCP caller has the protocol's provider role in the question cases. For `Count` the caller has the client role. All sockets use loopback with health checks off, so the results leave out wide-area network effects.

Each output line is a JSON object. Within each workload group, `perSecond` counts completed requests, entire streams, or reconnect cycles. `p50`, `p95`, and `p99` are pooled round-trip times in **milliseconds**, with individual counts and percentiles under `clients`. Churn includes the TCP connection and Duplex handshake and excludes the 10 ms wait. `fairness` is Jain's index for client completion counts within the group (1 means equal counts). Compare the small clients with `small-10` and the fast stream readers with `streams` to see how much other clients affect them.

`STREAM_WINDOW` sets the receive window for all stream readers. The benchmark uses 16 to exercise credit replenishment. Set `STREAM_WINDOW=default` to let the channel choose its normal window (4,096 for this protocol over TCP). The slow readers still pause every 16 items.

`IN_FLIGHT` sets the number of concurrent requests on each **small-request** connection. Each completed request is replaced immediately. Latency is measured per request, and fairness still compares sockets. To maintain a total of 500 outstanding requests while changing how many can share a batch, compare:

```sh
pnpm --filter @typeport/duplex-channel bench:clients node small-500
IN_FLIGHT=5 pnpm --filter @typeport/duplex-channel bench:clients node small-100
IN_FLIGHT=10 pnpm --filter @typeport/duplex-channel bench:clients node small-50
```

Set `SERVER_WORKERS` to run a [clustered Node server](duplex-channel/bench/clients/server.ts):

```sh
SERVER_WORKERS=2 pnpm --filter @typeport/duplex-channel bench:clients node large paced-utf8 small-500 streams
```

For workloads with one large sender (`large`, `paced`, `paced-utf8`, and Rust `borrowed`), use `ISOLATE_BULK=1` to connect that sender to a second server on a separate port. The other ten connections share the first server. This lets you compare two dedicated listeners with two workers sharing one port. Leave `SERVER_WORKERS` at 1 for the dedicated listeners. Check both the slowest client's count and group throughput: one worker can be busy while another is idle.

```sh
ISOLATE_BULK=1 pnpm --filter @typeport/duplex-channel bench:clients node large paced-utf8
```

Set `ENCRYPTION=noise` to use Duplex's own [security](../SPEC.md#security) with pinned identities on both sides, or `ENCRYPTION=tls` to run Duplex over TLS 1.3, where the client verifies a certificate created for the run by `openssl`. `TLS_CIPHER` selects the TLS cipher suite, by default `TLS_AES_256_GCM_SHA384`. The Node clients can limit the throughput of either server, so compare `cpu` as well.

```sh
ENCRYPTION=noise pnpm --filter @typeport/duplex-channel bench:clients rust small-10 large churn
ENCRYPTION=tls TLS_CIPHER=TLS_CHACHA20_POLY1305_SHA256 pnpm --filter @typeport/duplex-channel bench:clients node small-10
```

`cpu` measures server CPU time as a percentage of one core, including runtime threads. With multiple processes, the samples sum CPU time and RSS across all servers, including the cluster primary when present. Shared memory may appear in more than one process's RSS. `peakMiB` is the highest resident memory sample taken about every 250 ms. Both use `ps` and exclude the load generators; CPU precision depends on the platform's `ps` time resolution. `queued` contains driver queue samples in bytes for the paused socket.

## Regenerating checked-in modules

Install the full workspace with `pnpm install --frozen-lockfile` at the repository root. The [private workspace root](../../../package.json) supplies role, driver and collector packages to shared tests, examples and benchmarks. This keeps the build order acyclic: the roles import Channel, while Channel's integration tests exercise both roles.

Generator tests fail when checked-in modules are stale. From the repository root, regenerate a crate's TypeScript with (or every generated file with `make generate`):

```sh
UPDATE_TS=1 cargo test -p <crate>
```

| Generated files                                                                                                             | Owning crate     |
| --------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| `duplex-core/src/definition.generated.ts` and `duplex-transport/src/codec/definition.generated.ts`, from `libs/duplex/core` | `duplex-channel` |
| `duplex-channel/test/*.generated.ts`                                                                                        | `duplex-channel` |
| `test/calculator.*.generated.ts` in `duplex-client-driver-{stream,http,websocket}` and `duplex-provider-driver-http`        | `duplex-channel` |
| `duplex-client/test/*.generated.ts` and `duplex-provider/test/*.generated.ts`                                               | `duplex-ts`      |
| `duplex-transport-worker/test/support/*.generated.ts`                                                                       | `duplex-ts`      |
