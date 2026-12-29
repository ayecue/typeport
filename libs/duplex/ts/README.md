# Duplex for TypeScript

[Protocol definitions](../../../docs/protocols.md) · [Packages](#packages) · [Limits](../README.md#connections-and-limits) · [Specification](../SPEC.md)

## Packages

Install the shared peer dependencies once, plus the role and driver for each local endpoint. A Node TCP client with generated bindings needs:

```sh
npm install @typeport/duplex-core @typeport/duplex-transport @typeport/duplex-channel \
  @typeport/duplex-client @typeport/duplex-client-driver-stream \
  @typeport/typedef-core @typeport/typecast-binary
```

For a provider, replace `duplex-client` with `duplex-provider` in both role packages. All package names below use the `@typeport/` scope.

| Transport | Client | Provider |
|---|---|---|
| Node streams, TCP, TLS | [duplex-client-driver-stream](duplex-client-driver-stream/) | [duplex-provider-driver-stream](duplex-provider-driver-stream/) |
| HTTP | [duplex-client-driver-http](duplex-client-driver-http/) | [duplex-provider-driver-http](duplex-provider-driver-http/) |
| WebSocket | [duplex-client-driver-websocket](duplex-client-driver-websocket/) | [duplex-provider-driver-websocket](duplex-provider-driver-websocket/) |
| Workers and child processes | [duplex-client-driver-worker](duplex-client-driver-worker/) | [duplex-provider-driver-worker](duplex-provider-driver-worker/) |
| [Keyed snapshots](../README.md#delivery) | [duplex-client-strategy-snapshot](duplex-client-strategy-snapshot/) | [duplex-provider-strategy-snapshot](duplex-provider-strategy-snapshot/) |

## Generated modules

[Generate](../../../docs/generation.md) one ES module per role. Import messages, channels and routers from the local role's module. Each module declares its own classes. Structs and messages take field objects; union variants support `instanceof`. Use `bigint` for 64-bit integers, `number` for other numbers and `Uint8Array` for bytes.

### Channels and streams

Prepare one transport per driver, attach all initial channels, then call `start()`. Use `TransportOptions.scheduler` to replace the clock and task scheduler. Channel options include `limits`, `streamWindow`, `maxMessage`, `healthCheck`, `skipValidation` and `codec`. Configure the same payload codec on both peers. For example, with the [calculator major 1 client](duplex-test-support/src/fixtures/calculator.client.generated.ts):

```ts
import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { Add, Count, UserChannel } from './calculator.client.js';

const owner = ClientStreamDriver.dial({ host: '127.0.0.1', port: 8080 });
const user = new UserChannel(owner.transport, { routers: [userRouter] });
owner.start();

const sum = await user.send(new Add({ a: 20n, b: 22n }));
const count = user.send(new Count({ to: 3 }));
const phase = await count.start();
for await (const item of count) console.log(item);
const total = await count.end();
```

`userRouter` handles reverse calls such as `Confirm`. Pass initial `routers` in the constructor. `use(...routers)` appends message routers. Handlers can return a result, return a promise or call `next()` to delegate. For large results return `context.respondWith(() => buildResult())`.

| `send` or `sendPrompt` | Result |
|---|---|
| Notification | `void` |
| Single response | `Promise<Response>` |
| Response stream | `ResponseStream` with `start()`, async iteration and `end()` |
| Request stream | `{ stream, response }`; await `stream.send(item)` or `stream.sendAll(items)`, then `stream.end(value)` |

Pass `{ signal, bundle }` as the second argument for cancellation and batching. Handlers observe `context.signal`. A full destination makes a write wait or fail with `Overload`. A stream permits 4,096 items waiting for credit; await writes to stay within the limit. Refused writes are discarded.

Handlers iterate `IncomingStream` and await its `end()` for the request end value. On `ResponseWriter`, call `start(value)` first for a declared start, even for an empty stream. Await item writes and return the terminal value from the handler. `finish()` waits for outstanding items. Import stream interfaces and `RouteContext` with `import type` from `@typeport/duplex-channel`.

### Handshake, state, and errors

Pass `{ open: payload }` to the client only for a declared `open`. A provider with a declared handshake takes `handshakeHandlers` at construction. Each `routeHandshake` returns an acknowledgement, delegates with `next()` or throws `HandshakeDenial.create(refusal)`. Exhausting the chain refuses with `UnhandledMessage`. Protocols without a handshake accept compatible clients automatically.

```ts
import { HandshakeDenial, type HandshakeHandler } from '@typeport/duplex-provider';
import { Credentials, Denial, ServiceChannel, Session } from './login.provider.js';

const authenticate: HandshakeHandler<Credentials, Session> = {
  routeHandshake(open) {
    if (open.token !== expectedToken) throw HandshakeDenial.create(Denial.WrongToken);
    return new Session({ greeting: `Welcome, ${open.user}` });
  }
};
const service = new ServiceChannel(transport, { handshakeHandlers: [authenticate], routers: [directory] });
```

`subscribeHandshake` reports the initial state, including a provider that resumes listening. Subscribe immediately after construction with `subscribeHandshake`, `subscribeAck`, `subscribeHealth`, `subscribeClose` and the client's `subscribeFailure`. Narrow `channel.state.kind` with `ConnectionStateKind`: `Active` carries `version`, `ack` and `deprecation`; `Failure` exposes `reason`, `refusal` and optional `versionRefusal` diagnostics. A provider can listen again after a close event. `closeEvent` resolves with the final `ErrorCode`.

Catch `ChannelError` from `@typeport/duplex-transport`. Its `kind` distinguishes declared `Failure` (`ChannelError.fail(value)`), `Rejection`, `ChannelEnd`, `Unavailable` and `Invalid` with a violation.

### Migrations

Set [`migrations`](../../../docs/generation.md#typeporttoml) to `true`, `"automatic"` or `"manual"` to generate older major modules and provider adapters. Use `"types"` for the modules alone. Extend the [generated migration](duplex-test-support/src/fixtures/calculator.provider.migration.generated.ts) and implement its abstract rewrites, or write a custom migration with `MigrationBuilder` from `@typeport/duplex-provider`.

Pass `{ migrations: [new Upgrade()] }` when constructing the provider channel. For per-connection state, use `Migration.perConnection(older, newer, context => new StatefulUpgrade(context))`. Register steps in any order, including direct jumps such as `1 → 3`. Every path must reach the listener's major without cycles. Migrations can convert handshake payloads (`migrateOpen`, `migrateAck`, `migrateRefusal`) and intercept legacy messages (`isIntercepted`, `intercept`). Handshake handlers and migrations stay fixed for the channel's lifetime.

### Tags

Read static `tags` and `fields` on generated classes. Union variants have their own metadata. The enum namespace exposes `tags` and `members`. Query these with `Tag.find`, `Tag.findAll` and `FieldMetadata.findByTag` from `@typeport/typedef-core`. See [tag declarations](../../../docs/protocols.md#tags).

## Connecting and listening

For a Node TCP provider, supply a router derived from the [generated provider router](duplex-test-support/src/fixtures/calculator.provider.generated.ts). The listener calls `configure` before starting each connection and disposes its result on disconnect.

```ts
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { CalculatorChannel } from './calculator.provider.js';

const listener = await ProviderStreamDriver.listen({
  host: '127.0.0.1', port: 8080, maxConnections: 1000, backlog: 511, idleTimeoutMs: 0,
  configure(transport) {
    const channel = new CalculatorChannel(transport, { routers: [calculatorRouter] });
    return { dispose: () => channel.close() };
  },
  onError: console.error
});
```

`idleTimeoutMs: 0` disables the timeout. `listener.dispose()` closes the listener and its connections. `dial` and `listen` own their sockets. `accept` defaults to owned, `adopt`, `adoptTcp` and `adoptChild` to borrowed; override with `owned`. `adoptStdio` always borrows. Borrowed input stays paused and the streams remain reserved until pending writes finish. `adoptChild` covers only the pipes.

### Using both roles on one transport

Stream and worker drivers accept `additionalAttachments`. For example, import `providerStreamAttachment` from `@typeport/duplex-provider-driver-stream` and pass `additionalAttachments: [providerStreamAttachment]` to `ClientStreamDriver.dial`. Attach the opposite roles at the remote end. Worker equivalents are `clientWorkerAttachment` and `providerWorkerAttachment`.

### HTTP

```ts
import { Downstream, HttpDriver } from '@typeport/duplex-client-driver-http';
import { Transport } from '@typeport/duplex-transport';

const driver = new HttpDriver({ url: 'https://example.org/duplex', downstream: Downstream.Events });
const owner = Transport.prepare(driver);
const user = new UserChannel(owner.transport);
owner.start();
```

Match `downstream` on `HttpServer.listen({ downstream, configure }, { port })` or an existing server's `HttpHandler`: `Downstream.LongPoll`, `Downstream.Stream` or `Downstream.Events`. Set `allowOrigin` for cross-origin pages. Client `maxPostBytes` and `maxRecordBytes` and provider `maxBody` and `maxBacklog` each default to 16 MiB. Only an advancing [receive cursor](../../../docs/duplex-flow-control.md#http-receive-cursor) allows another streaming GET after clean EOF.

### WebSocket

`WebSocketConnector.connect({ url })` prepares the client. Pass the `ws` constructor as `WebSocket` on Node for tracked writes and read pausing. The global WebSocket lacks both features. `WebSocketListener` accepts upgrades at a configured `path` and `origin`; `'*'` allows every origin. Use `handleUpgrade` with an existing server or `WebSocketProvider.adopt` for an open `ws` socket. Set `maxPayload` and `maxPendingBytes` on providers; both default to 16 MiB on clients. During a pause, `ws` can finish decoding up to 1,024 queued messages totalling at most `maxPayload` bytes. Exceeding either limit ends the transport with `Overload`.

## Workers

`ProviderWorkerDriver.connect(worker, factories, options)` creates a main port, calls the channel factories and transfers the ports before startup. Use `ClientWorkerDriver` for a client host. For a channel on another transport, pass a relay port and its owner in `options.ports`:

```ts
const relay = Relay.attach(upstream, Calculation.channelId, Role.Client);
const host = ProviderWorkerDriver.connect(worker, factories, {
  ports: [{ channelId: Calculation.channelId, port: relay.port, owner: relay }]
});
```

`Relay` comes from `@typeport/duplex-relay` and `Role` from `@typeport/duplex-core`. The role belongs to the channel in the worker. A [relay](../../../docs/duplex-flow-control.md#relays) pauses shared reads until the port acknowledges its batch. Upgrade both ends together.

In the worker, install `WorkerBootstrap.accept` before the first `await`. Claim every port synchronously, including the main one. Use `listen` for multiple hosts.

```ts
import { clientWorkerAttachment, WorkerBootstrap } from '@typeport/duplex-client-driver-worker';

const scope = await WorkerBootstrap.accept(self, (ports) => ({
  script: new ScriptChannel(ports.claimMain([clientWorkerAttachment])),
  user: new UserChannel(ports.claimChannel(Calculation, [clientWorkerAttachment]))
}));
```

`scope.dispose()` ends the worker transports. `host.close()` closes channels and supplied owners and terminates the worker. Reuse a port's transport across channels. Replacement requires an idle, drained transport with reads resumed and no secure session.

For child processes install `@typeport/duplex-transport-stream` and import `ClientProcess` or `ProviderProcess` from the worker package's `/process` entry. Call `spawn({ program, args })`, attach channels and call `start()`. The child calls `serve(configure)` and reserves stdout for records. `stop(grace)` ends input and kills the child after the grace period (default 5,000 ms).

## Security

```ts
import { Security, SecurityRole } from '@typeport/duplex-security';

const security = new Security({
  role: SecurityRole.Initiator,
  identity: clientSecretKey,
  verify: Security.createPinnedKeyVerifier([providerPublicKey]),
  signBatches: true
});
```

Use `Transport.prepare(driver, { security })` or pass `transport: { security }` in driver options. Use `Responder` at the other end. `identity` is a 32-byte Ed25519 secret. `Security.derivePublicKey` derives its public key. Omitting `verify` allows unauthenticated peers. Both ends must agree on `signBatches`. [Security failures](../SPEC.md#security) close the transport with `Insecure`.

## Drivers and backpressure

Before disposing an owner, close its channels and `await owner.transport.drain(signal)` for local completion. Drain and relays require tracked drivers: streams, worker ports or `ws`. For HTTP and global WebSockets, disposal can interrupt accepted writes. `owner.dispose()` also releases an unstarted driver.

Custom drivers extend [Driver](duplex-transport/src/driver/contract.ts). `open(receiver)` returns a cleanup function. Honor pauses received before opening. `dispose()` must also handle setup failure.

- Pass each batch once to `receive` or `receiveReusable`; only `true` permits immediate reuse. At clean record boundaries call `handleEndOfStream`, otherwise `handleDisconnect`.
- Follow the [submission contract](../SPEC.md#driver-completion). After `Submission.PENDING`, call `completeWrite(sequence)` once or disconnect. A synchronous completion returns `Submission.COMPLETE`. Untracked drivers use `Submission.UNTRACKED`. `Submission.fail(reason)` ends the transport.
- Report `getQueuedBytes()` and `recordCapacity` (`available` now, `limit` when empty). After `isWritable` becomes false call `resumeWrites()` when space returns. Set `reportsSubmissionFailures` only when every failed write is reported.

For [monitoring](../../../docs/monitoring.md) use `@typeport/duplex-event-log`, `@typeport/duplex-metrics-transport`, `@typeport/duplex-metrics-channel` or the optional `@typeport/duplex-opentelemetry` adapter. See [benchmarks](../../../bench/README.md) for performance tests.
