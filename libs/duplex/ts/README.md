# Duplex TypeScript packages

This folder contains the TypeScript core, generated-code support, and client drivers. Protocol syntax and compatibility rules are defined in [`docs/protocols.md`](../../../docs/protocols.md); runtime behavior is normative in [`libs/duplex/SPEC.md`](../SPEC.md).

## Packages

| Package | Purpose |
|---|---|
| [`@typeport/duplex-core`](duplex-core/) | Client and provider channels over any driver; generated code reads and writes with `@typeport/typecast-binary` |
| [`@typeport/duplex-driver-worker`](duplex-driver-worker/) | `MessageTargetDriver` for one batch per `postMessage`, and `WorkerHost`/`WorkerScope` for worker-owned channels and relays |
| [`@typeport/duplex-driver-stream`](duplex-driver-stream/) | Node `StreamDriver` for batches with length headers over standard input/output, child processes, and TCP connections |
| [`@typeport/duplex-driver-http`](duplex-driver-http/) | Browser and Node `HttpDriver` client; POST batches upstream and long polls, server-sent events, or a streamed binary body downstream |
| [`@typeport/duplex-driver-websocket`](duplex-driver-websocket/) | Browser and Node `WebSocketDriver` client; one binary WebSocket message per batch |

The packages belong to the repository's pnpm workspace, with `@typeport/emitter` and `@typeport/handle-error` in this folder, `presets` at the root, `@typeport/typedef-core` in [`libs/typedef/ts`](../../typedef/ts/) and the `@typeport/typecast-*` packages in [`libs/typecast/ts`](../../typecast/ts/). From the repository root, run:

```sh
pnpm install
pnpm test        # Vitest in every package
pnpm typecheck
pnpm build       # dist/ in every package
```

Packages import each other's sources through the `source` export condition, so tests and typechecks do not require a build. Vitest obtains external folders from `inject(name)` using [`config.ts`](config.ts).

## Generated modules

Define a protocol once in a [definition folder](../../../docs/protocols.md). `typeport generate ts` ([generation.md](../../../docs/generation.md)) writes one module per role from a selected major, with the `duplex-ts` crate: `calculator.client.ts` or `calculator.provider.ts` declares the protocol, its types and codecs, and that peer's router and channel. A project that serves both peers generates both; each module declares its own classes. The Rust and TypeScript generators consume the same resolved plan; both implementations also verify the shared [conformance fixtures](../fixtures/binary.json).

A generated module contains:

| Declaration | API |
|---|---|
| Struct | A class constructed from its fields, such as `new Step({ name, result })`, with a getter per field |
| Union | An abstract base class and one class per variant in its namespace, such as `new Output.Print({ ... })`; use `instanceof` to discriminate variants |
| Enum | A numeric TypeScript `enum` |
| Binary codecs | `value.write(writer)` and `Type.read(reader)` for structs, unions, and messages |
| Message | A `Message<Sender, Fields, Exchange>` subclass with static `id`, `since`, and `sender`; its exchange is `ValueResponse<R, F>`, `StreamResponse<Start, End, Item, F>`, `StreamExchange<End, Item, F>`, or empty for a notification. Message classes also write and read their exchange segments |
| Peer enum | Protocol peers with their role numbers, such as `IoPeer.Program = 0` and `IoPeer.Page = 1` |
| Protocol | Channel id, versions, fingerprints, deprecation status, peers, messages by receiver, capabilities, and optional handshake |
| Router | A method named `on<Message>` for each handled message; unhandled calls continue through `next()` |
| Channel | A channel class constructed over a `Transport` or `Driver`, with optional `ChannelOptions` and, for a client handshake, an opening payload |

All 64-bit integers use `bigint`; other numbers use `number`, and bytes use `Uint8Array`. Construct a role channel as `new PageChannel(transport, options)`, or pass a declared client opening payload as `new MemberChannel(transport, open)`.

### Channels and streams

```ts
const user = new UserChannel(driver, { healthCheck: false });
const sum = await user.send(new Add({ a: 1n, b: 2n }));
```

`channel.send(message)` returns a value based on the message exchange:

| Exchange | Return value |
|---|---|
| Notification | `void` |
| Single response | `Promise<Response>` |
| Streamed response | `ResponseStream`, with `start()`, async iteration over items, and `end()` |
| Message with an outgoing stream | `{ stream, response }`; use `stream.send(item)`, `stream.sendAll(items)`, and `await stream.end(value)` |

```ts
const response = user.send(new Count({ to: 3 }));
const phase = await response.start();
for await (const item of response) console.log(item);
const total = await response.end();
```

For a streamed response handler, `RouteContext.responseWriter` provides `start`, `send`, `sendAll`, and `finish`. Declare its start before sending items when the response has one, and return the response end from the handler. For an incoming message stream, iterate `RouteContext.incomingStream` and call `end()` for its end value.

At most 4096 items may wait for receiver credit in a TypeScript stream outbox. Beyond that, `send` rejects as `Overload`; await each `send` or use `sendAll`. The core credit, timeout, cancellation, and limit rules are in [`SPEC.md`](../SPEC.md#messages-and-streams).

Pass `{ signal }` as the send options to cancel a message. A request handler observes cancellation through `RouteContext.signal`. Queued messages wait for connection establishment and use the negotiated minor.

### Connection state and errors

Connection state is represented by `ConnectionInit`, `ConnectionActive`, `ConnectionFailure`, or `ConnectionEnd`:

- `ConnectionActive` exposes `ack`, `version`, and `deprecation`.
- `ConnectionFailure` exposes `reason` and `refusal`.
- `subscribeOpen`, `subscribeAck`, `subscribeFailure`, and `subscribeClose` run their hooks when the corresponding state is entered; `subscribeHealth` reports health changes.
- Channel startup is deferred one task, so hooks registered immediately after construction observe the first state. A throwing hook does not stop the channel or other hooks.
- `closeEvent` resolves with the channel's final close reason.

A provider router accepts a declared handshake in `handleConnect` by returning its acknowledgement payload. It denies the opening by throwing `ChannelError.deny(refusal)`. Protocols without a handshake accept compatible clients automatically.

Response errors are `ChannelError` values:

| `ChannelErrorKind` | Meaning |
|---|---|
| `Failure` | Declared failure in `failure`; handlers create it with `ChannelError.fail(failure)` |
| `Denial` | Handshake denial with its refusal payload |
| `Rejection` | Protocol rejection with an `ErrorCode` |
| `ChannelEnd` | Connection or channel termination with an `ErrorCode` |
| `Unavailable` | The negotiated version cannot carry the value or message |
| `Invalid` | Validation failed with a `Violation` |

### Options, transports, and relays

`ChannelOptions` controls health checks, limits, stream window, maximum message size, validation, and batching. Use `{ bundle: Bundle.createWithKey(1) }` to assign a channel or message to a batching bundle. Channels sharing a driver also share its `Transport`, and every transport in a realm shares `Hub.current`. Hubs schedule inbound handling and outbound writes according to the [runtime specification](../SPEC.md#runtime).

Construct a `Transport` with `{ security }` to enable the Noise handshake, encrypted batches, Ed25519 identities, and optional signed batches. The security contract and failure behavior are in [`SPEC.md`](../SPEC.md#security).

`transport.relay(protocol, peer)` returns a relay with a `MessagePort` for a channel in another worker. It follows and closes only that channel's connection as specified in [`SPEC.md`](../SPEC.md#runtime).

### Migrations

`duplex_ts::Module::generate_migration(older_versions, newer_versions, older_module, newer_module, source)` generates an abstract migration class for consecutive majors, between the role modules `older_module` and `newer_module`; a target with `migrations = true` writes it as `calculator.v1.provider.migration.ts`. Identical segments have default rewrites; override generated methods for incompatible segments.

Register a migration on a provider channel:

```ts
// Upgrade extends CalculationMigration1 and implements its required rewrites.
channel.addMigration(new Upgrade());
```

The provider can then serve the older major through the migration path defined in [`docs/protocols.md`](../../../docs/protocols.md#migrations).

### Tags

Generated declarations expose definition tags without affecting their binary layout:

| Definition item | TypeScript metadata |
|---|---|
| Protocol, message, struct, union, or enum | Static `tags`; enum tags are in the enum's namespace |
| Fields of a message, struct, or variant | Static `fields`, each `{ name, property, tags }` |
| Union variant | The variant class's `fields` and `tags` |
| Enum member | The enum namespace's `members` |

Use `Tag.find`, `Tag.findAll` and `FieldMetadata.findByTag` from `@typeport/typedef-core` to query this metadata. Tag declaration rules are canonical in [`docs/protocols.md`](../../../docs/protocols.md#tags).

## Receiving batches over Node streams

`StreamDriver` normally calls `Receiver.receive(batch)`. A receiver can also implement
`receiveReusable(batch)` for batches assembled across reads. The driver calls one method per
batch. Return `true` only if no code will read those bytes again. The transport can release a
batch of fragments once the message assembler has copied them. The transport retains the batch if any
endpoint needs the original bytes, an endpoint lacks `receiveReusable`, or the session is secure.
See [record storage](../../../docs/codecs.md#streams-of-records) for the reuse limit. Drivers still own
every outbound batch passed to `Driver.send`.

### Batching writes

Send independent requests on the same connection before awaiting their responses. For example,
given a bounded set of `Add` requests, `await Promise.all(requests.map(request => user.send(request)))`
lets their frames share a batch. Choose a concurrency limit that fits the channel's pending-message
limit and the application's latency budget. Requests on different sockets always require separate writes.

The Node stream driver schedules stream segments and credit updates after the current promise
continuations. This lets a response end share a write with its last items, and lets a reader that
consumes several items at once send its credit updates together. The receiver still grants credit at
half the window. A full batch or channel close flushes immediately. A continuous chain of awaited
writes also flushes after 1,024 further writes while the callback is pending.

Custom drivers can implement `Driver.deferStreamFlush(flush)` to run `flush` once after the current
promise jobs. The transport calls this hook from a deferred task. Drivers that omit it keep the
standard microtask scheduling.

### Serving TCP connections on multiple Node processes

Use [Node's cluster module](https://nodejs.org/api/cluster.html) to share a listening port.
Create the `StreamDriver`, channels and routers inside each worker's connection callback. For
example, with a generated `CalculatorChannel` and an application `Calculator` router:

```ts
import cluster from 'node:cluster';
import { createServer } from 'node:net';
import { StreamDriver } from '@typeport/duplex-driver-stream';

if (cluster.isPrimary) {
  for (let i = 0; i < 2; i++) cluster.fork();
} else {
  createServer((socket) => {
    const driver = StreamDriver.createFromTcp(socket);
    new CalculatorChannel(driver).use(new Calculator());
  }).listen(8080, '127.0.0.1');
}
```

Each worker has its own hub, memory and event loop. It decodes and handles a connection's messages
in order without copying decoded values between processes. Application state shared by multiple
clients needs explicit coordination across workers. Node distributes new connections without migrating existing connections. If bulk traffic needs to be isolated from latency-sensitive requests, use
separate listener processes and direct each class of traffic to its own port.

## Worker channels

`WorkerHost` declares each channel once and exposes the typed result as `host.channels`:

```ts
import { WorkerHost } from '@typeport/duplex-driver-worker';
import { KeyboardInput, PageChannel } from './io.provider.generated.js';

const host = new WorkerHost(new Worker(url, { type: 'module' }), {
  io: {
    channelClass: PageChannel,
    routers: [new OutputRouter(render), new KeyboardInput(window)]
  }
});
host.channels.io.subscribeHealth((health) => showHealth(health));
host.channels.io.closeEvent.then((reason) => showFailure(reason));
```

`OutputRouter` and `KeyboardInput` stand for the page's own routers of the io protocol's messages. The host sends its own `MessagePort` first, followed by ports for relays declared with `{ relays: [{ transport, protocol, peer }] }`. The message data is a `Uint32Array` of relayed channel ids. `host.transport` can also carry channels not listed in the declarations. Closing the host or a worker failure closes declared and relayed connections with the host's reason.

In the worker, call `await WorkerScope.accept(self)` while the script starts. Open a channel over `scope.findTransport(protocol)` to select its relayed transport or fall back to `scope.transport`; use `scope.findPortTransport(protocol)` when a missing relay should return `undefined`. Rust workers use the equivalent `duplex-driver-web::WorkerScope::accept()` API.

## Measuring request latency

Run `pnpm --filter @typeport/duplex-core bench:tcp` to measure requests over TCP loopback on Node.
The benchmark warms up each connection and reports median and p95 times in microseconds, measured
from the start of the first send. `submit` ends when all sends have returned, `complete` when all
responses have arrived. `first small reply` tracks the first 32-byte request in a burst, including
when a 1 MiB request precedes it. Compare runs on an idle machine.

### Multiple TCP clients

The [client benchmark](duplex-core/bench/clients/run.ts) starts a new server for each case.
Each TCP connection has its own transport. By default a single thread runs the server's Duplex handlers.
Separate Node processes drive the connections:

```sh
pnpm --filter @typeport/duplex-core bench:clients node
cargo build --release -p duplex-driver-stream --example clients --features security
pnpm --filter @typeport/duplex-core bench:clients rust
```

For a comparison across all three servers, use the same generated `Log` and `Progress` notifications.
Each client waits for `Progress` before sending another `Log`. The .NET provider supports only these
cases in this harness. Its stream driver also uses a reader thread per socket. Use `ENCRYPTION=noise`
for encrypted traffic. The .NET TLS benchmark uses its own certificate and runs separately.

```sh
dotnet build libs/duplex/dotnet/duplex-bench -c Release
pnpm --filter @typeport/duplex-core bench:clients node notify-10 notify-500
pnpm --filter @typeport/duplex-core bench:clients rust notify-10 notify-500
pnpm --filter @typeport/duplex-core bench:clients dotnet notify-10 notify-500
```

Append case names to select a subset, for example `node small-10 large paused`. Run on an idle machine with `ps` available and enough file descriptors for the server sockets. Each group uses
up to `WORKERS` processes (default 5), with one outstanding operation per connection by default. Clients run
for one second to warm up, then count completions over `DURATION_MS` (default 3000). A slower
response postpones the next send, so throughput measures this closed-loop workload.

| Case | Load on the server |
|---|---|
| `small-1`, `small-10`, `small-50`, `small-100`, `small-500` | Each client repeats a `Confirm` request with a 32-byte question. |
| `notify-1`, `notify-10`, `notify-100`, `notify-500` | Each client sends `Log("a short log line")` and checks that the reply reports `Phase.Active`. These are the default cases for `dotnet`; select them explicitly for `node` or `rust`. |
| `large`, `borrowed` | Ten small clients plus one repeating a 4 MiB question. `borrowed` uses the Rust server's `handle_ref` for all eleven clients. |
| `paced`, `paced-utf8` | Same as `large`, with one 4 MiB question scheduled every 40 ms (100 MiB/s). Missed sends are skipped. `paced` uses ASCII; `paced-utf8` uses two-byte `é` characters followed by `x?` for the same encoded length. |
| `paused` | Ten small clients plus one that stops reading while the server sends three 3 MiB `Log` notifications. The benchmark checks the driver's write queue during the pause and verifies delivery after the reader resumes. |
| `streams`, `send-all`, `mixed` | Ten clients read `Count` responses of 256 items. `send-all` uses `sendAll` or `send_all` in place of individual sends. `mixed` adds two readers that wait 5 ms after every 16 items except the last group. Clients check item order and the final sum. |
| `churn` | Ten small clients plus one that connects, sends a request, disconnects, and waits 10 ms before reconnecting. |

`Confirm` goes from the calculator to the user, so the TCP caller has the protocol's provider
role in the question cases. For `Count` the caller has the client role. All sockets use loopback
with health checks off, so the results leave out wide-area network effects.

Each output line is a JSON object. Within each workload group, `perSecond` counts completed
requests, entire streams, or reconnect cycles. `p50`, `p95` and `p99` are pooled round-trip times
in **milliseconds**, with individual counts and percentiles under `clients`. Churn includes the
TCP connection and Duplex handshake and excludes the 10 ms wait. `fairness` is Jain's index
for client completion counts within the group (1 means equal counts). Compare the small clients
with `small-10` and the fast stream readers with `streams` to see how much other clients affect them.

`STREAM_WINDOW` sets the receive window for all stream readers. The benchmark uses 16 to
exercise credit replenishment. Set `STREAM_WINDOW=default` to let the channel choose its normal
window (4096 for this protocol over TCP). The slow readers still pause every 16 items.

`IN_FLIGHT` sets the number of concurrent requests on each **small-request** connection.
Each completed request is replaced immediately. Latency is measured per request, and fairness
still compares sockets. To maintain a total of 500 outstanding requests while changing how many
can share a batch, compare:

```sh
pnpm --filter @typeport/duplex-core bench:clients node small-500
IN_FLIGHT=5 pnpm --filter @typeport/duplex-core bench:clients node small-100
IN_FLIGHT=10 pnpm --filter @typeport/duplex-core bench:clients node small-50
```

Set `SERVER_WORKERS` to run a [clustered Node server](duplex-core/bench/clients/server.ts):

```sh
SERVER_WORKERS=2 pnpm --filter @typeport/duplex-core bench:clients node large paced-utf8 small-500 streams
```

For workloads with one large sender (`large`, `paced`, `paced-utf8` and Rust `borrowed`), use
`ISOLATE_BULK=1` to connect that sender to a second server on a separate port. The other ten
connections share the first server. This lets you compare two dedicated listeners with two
workers sharing one port. Leave `SERVER_WORKERS` at 1 for the dedicated listeners. Check both
the slowest client's count and group throughput: one worker can be busy while another is idle.

```sh
ISOLATE_BULK=1 pnpm --filter @typeport/duplex-core bench:clients node large paced-utf8
```

Set `ENCRYPTION=noise` to use Duplex's own [security](../SPEC.md#security) with pinned identities on
both sides, or `ENCRYPTION=tls` to run Duplex over TLS 1.3, where the client verifies a certificate
created for the run by `openssl`. `TLS_CIPHER` selects the TLS cipher suite, by default
`TLS_AES_256_GCM_SHA384`. The Node clients can limit the throughput of either
server, so compare `cpu` as well.

```sh
ENCRYPTION=noise pnpm --filter @typeport/duplex-core bench:clients rust small-10 large churn
ENCRYPTION=tls TLS_CIPHER=TLS_CHACHA20_POLY1305_SHA256 pnpm --filter @typeport/duplex-core bench:clients node small-10
```

`cpu` measures server CPU time as a percentage of one core, including runtime threads.
With multiple processes, the samples sum CPU time and RSS across all servers, including the
cluster primary when present. Shared memory may appear in more than one process's RSS.
`peakMiB` is the highest resident memory sample taken about every 250 ms. Both use `ps` and
exclude the load generators; CPU precision depends on the platform's `ps` time resolution.
`queued` contains driver queue samples in bytes for the paused socket.

## Regenerating checked-in modules

Generator tests fail when checked-in modules are stale. From the repository root, regenerate a crate's TypeScript with (or every generated file with `make generate`):

```sh
UPDATE_TS=1 cargo test -p <crate>
```

| Generated files | Owning crate |
|---|---|
| `duplex-core/src/definition.generated.ts` from `libs/duplex/core` | `duplex-core` |
| `duplex-core/test/*.generated.ts` | `duplex-core` |
| `duplex-driver-worker/test/support/*.generated.ts` | `duplex-ts` |
| `duplex-driver-stream/test/calculator.client.generated.ts` | `duplex-driver-stream` |
| `duplex-driver-http/test/calculator.client.generated.ts` | `duplex-driver-http` |
| `duplex-driver-websocket/test/calculator.client.generated.ts` | `duplex-driver-websocket` |
