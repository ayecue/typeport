# Duplex .NET

The C# implementation of [`libs/duplex/SPEC.md`](../SPEC.md), divided like the Rust crates and npm packages.

## Packages

An application references the role packages it uses and one driver for each: `Typeport.Duplex.Client` with
`Typeport.Duplex.Client.Driver.*`, `Typeport.Duplex.Provider` with `Typeport.Duplex.Provider.Driver.*`, or both. The
other libraries follow as dependencies or are optional.

| Folder | Package | Contents |
|---|---|---|
| [`duplex-client`](duplex-client/) | `Typeport.Duplex.Client` | `ClientChannel`, opening retries, `Ack` verification and `VersionRefusal` |
| [`duplex-provider`](duplex-provider/) | `Typeport.Duplex.Provider` | `ProviderChannel`, listening, version negotiation and handshake decisions |
| [`duplex-channel`](duplex-channel/) | `Typeport.Duplex.Channel` | `DuplexChannel`, `Router`, sessions, exchanges, streams and `ChannelOptions` |
| [`duplex-transport`](duplex-transport/) | `Typeport.Duplex.Transport` | `Hub`, `Transport`, driver and security contracts, frames, dispatch and the writer |
| [`duplex-core`](duplex-core/) | `Typeport.Duplex.Core` | Protocol descriptors and wire values, without I/O or codecs |

These five use the namespace `Typeport.Duplex`. The namespace of the other packages is their package name, unless the
table names another.

| Folder | Package | Contents |
|---|---|---|
| [`duplex-client-driver-stream`](duplex-client-driver-stream/) | `Typeport.Duplex.Client.Driver.Stream` | `ClientStreamDriver`: connects over TCP or adopts a stream |
| [`duplex-provider-driver-stream`](duplex-provider-driver-stream/) | `Typeport.Duplex.Provider.Driver.Stream` | `TcpServer` and `ProviderStreamDriver` |
| [`duplex-transport-stream`](duplex-transport-stream/) | `Typeport.Duplex.Transport.Stream` (namespace `Typeport.Duplex.IO.Stream`) | `StreamDriver`, shared by both |
| [`duplex-client-driver-http`](duplex-client-driver-http/) | `Typeport.Duplex.Client.Driver.Http` | `HttpDriver` over `HttpClient` |
| [`duplex-provider-driver-http`](duplex-provider-driver-http/) | `Typeport.Duplex.Provider.Driver.Http` | `HttpProvider`, with an ASP.NET Core adapter on `net10.0` |
| [`duplex-transport-http`](duplex-transport-http/) | `Typeport.Duplex.Transport.Http` (namespace `Typeport.Duplex.IO.Http`) | `HttpMode` and the HTTP codecs |
| [`duplex-client-driver-websocket`](duplex-client-driver-websocket/) | `Typeport.Duplex.Client.Driver.WebSocket` | `WebSocketConnector` over `ClientWebSocket` |
| [`duplex-provider-driver-websocket`](duplex-provider-driver-websocket/) | `Typeport.Duplex.Provider.Driver.WebSocket` | `WebSocketProvider`, with a `WebSocketListener` for ASP.NET Core on `net10.0` |
| [`duplex-transport-websocket`](duplex-transport-websocket/) | `Typeport.Duplex.Transport.WebSocket` (namespace `Typeport.Duplex.IO.WebSocket`) | `WebSocketConnection`, shared by both |
| [`duplex-client-driver-worker`](duplex-client-driver-worker/) | `Typeport.Duplex.Client.Driver.Worker` | `ClientWorkerDriver` for ports, and for child processes on `net10.0` |
| [`duplex-provider-driver-worker`](duplex-provider-driver-worker/) | `Typeport.Duplex.Provider.Driver.Worker` | `ProviderWorkerDriver`, the same for providers |
| [`duplex-transport-worker`](duplex-transport-worker/) | `Typeport.Duplex.Transport.Worker` (namespace `Typeport.Duplex.IO.Worker`) | `WorkerPort` connects two hubs. On `net10.0`, `WorkerAttachment` also connects processes over standard I/O. |
| [`duplex-security`](duplex-security/) | `Typeport.Duplex.Security` | `NoiseSecurity`, which encrypts transports; depends on `BouncyCastle.Cryptography` |
| [`duplex-strategy`](duplex-strategy/) | `Typeport.Duplex.Strategy` | Contracts of ordered planners and delivery strategies |
| [`duplex-strategy-batch`](duplex-strategy-batch/) | `Typeport.Duplex.Strategy.Batch` | Default ordered planner |
| [`duplex-strategy-snapshot`](duplex-strategy-snapshot/) | `Typeport.Duplex.Strategy.Snapshot` (namespace `Typeport.Duplex.Strategy`) | Optional [keyed snapshots](../README.md#delivery) |
| [`duplex-client-strategy`](duplex-client-strategy/) | `Typeport.Duplex.Client.Strategy` | `ClientSession`: custom keyed delivery for one connection of a client |
| [`duplex-client-strategy-batch`](duplex-client-strategy-batch/) | `Typeport.Duplex.Client.Strategy.Batch` | Ordered and prompt sends of a client; `ClientChannel` uses it |
| [`duplex-client-strategy-snapshot`](duplex-client-strategy-snapshot/) | `Typeport.Duplex.Client.Strategy.Snapshot` | Optional typed snapshots that a client sends |
| [`duplex-provider-strategy`](duplex-provider-strategy/) | `Typeport.Duplex.Provider.Strategy` | `ProviderSession`: custom keyed delivery for one connection of a provider |
| [`duplex-provider-strategy-batch`](duplex-provider-strategy-batch/) | `Typeport.Duplex.Provider.Strategy.Batch` | Ordered and prompt sends of a provider; `ProviderChannel` uses it |
| [`duplex-provider-strategy-snapshot`](duplex-provider-strategy-snapshot/) | `Typeport.Duplex.Provider.Strategy.Snapshot` | Optional typed snapshots that a provider sends |
| [`duplex-metrics-transport`](duplex-metrics-transport/) | `Typeport.Duplex.Metrics.Transport` (namespace `Typeport.Duplex.Diagnostics.Network`) | Optional transport metrics and their reader |
| [`duplex-metrics-channel`](duplex-metrics-channel/) | `Typeport.Duplex.Metrics.Channel` (namespace `Typeport.Duplex.Diagnostics.Channel`) | Optional channel metrics and their reader |
| [`duplex-event-log`](duplex-event-log/) | `Typeport.Duplex.EventLog` (namespace `Typeport.Duplex.Diagnostics.Events`) | Optional bounded event log and its reader |

[`duplex-test-support`](duplex-test-support/) (generated protocols, scenarios and fixtures of the tests),
[`duplex-example-export`](duplex-example-export/) (exports samples of the collectors) and
[`duplex-bench`](duplex-bench/) aren't packed.

Every library targets `netstandard2.1`, so Unity's Mono can load it. The HTTP and WebSocket provider drivers, both
worker drivers and `Typeport.Duplex.Transport.Worker` also target `net10.0`, which includes their `src/Desktop/` files.

The `sources` folder of each library packs `<package>.Sources`, its `.cs` files for projects that compile them into
their own assembly ([docs/releasing.md](../../../docs/releasing.md#source-packages)). Core, Client and Provider must
have the same version: both role packages require the exact version of Core, and the build fails with `TPD001` if other
references override it. It fails with `TPD002` if a project receives a library both as an assembly and as sources.

## Roles and scope

Implemented runtime behavior:

- Binary layouts, batches, slices, and aliases.
- Fragmenting outgoing frames and reassembling fragmented incoming frames.
- Client opening (`ClientChannel`), retries on `Listen` and health-check ticks, `Ack` verification, refusal decoding,
  and `VersionRefusal` diagnostics. A client channel opens one connection and closes permanently on refusal, timeout, or
  close; reconnecting creates a new channel.
- Provider listening (`ProviderChannel`), `Open`/`Ack`/`Refuse`, and version and fingerprint negotiation. During an
  active session, the provider repeats the same `Ack` for a compatible `Open` with the same ID and returns `Busy` for
  a compatible `Open` with a different ID. It listens again after `OnEnd` until terminal close (`OnClose`).
- Declared handshake payloads (`open`, `ack`, `refusal`) on both roles, including asynchronous provider decisions via
  `HandleOpen` returning `ValueTask<OpenDecision<TAck, TDenial>>`. Protocols without a declared handshake accept
  automatically; protocols with a declared handshake refuse with `UnhandledMessage` when `HandleOpen` is unhandled.
- `Ping`/`Pong`, `Close`, health checks, and transport security verification before routing.
- Notifications in both directions, preconnection queueing within `ChannelOptions.MaxQueue` (default 2,048), validation
  of values against declared requirements and limits, and optional keyed snapshot delivery (`BindDelivery`,
  `OfferDelivery`, `InvalidateDelivery`, `FlushDelivery`).
- Typed unary requests and responses in both directions (`CallAsync<TResult>`), including declared failures
  (`CallResult<T, TFailure>`), reverse requests from provider to client, and independent exchange ID spaces per
  direction.
- Typed streaming exchanges in both directions: response streams (`IDownload<TStart, TItem, TResult>`), request streams
  (`IUpload<TItem, TEnd, TResult>`), and bidirectional streams
  (`IDuplexCall<TRequestItem, TRequestEnd, TStart, TResponseItem, TResult>`), with flow-controlled receive windows,
  per-exchange activity deadlines, cancellation, and capacity-aware response construction (`RespondWith`).
- Custom payload codecs through `IPayloadCodec` (covering messages, exchange segments, and handshake payloads),
  validated before endpoint registration.
- Per-channel admission and rejection bounds (`ChannelOptions.MaxQueue`, `MaxPending`, `MaxIncoming`, `MaxActive`,
  `MaxMessage`, `StreamWindow`), up to 16,384 deferred rejections per channel, and closing the affected channel with
  `Overload` if a rejection exceeds the limit or frame size.
- Byte streams, HTTP, WebSockets, ports between hubs and, on `net10.0`, child processes. Streams have a varuint length
  header before each batch, as in Rust and TypeScript.

Major-version migrations, relays, and a public drain API are outside the .NET runtime scope.

### Constructing channels and owning drivers

`Transport.Prepare(hub, driver, options, security)` takes ownership of a driver and returns a `PreparedTransport`. Most
drivers have a shorter `Prepare` of their own. Attach the channels to its `Transport`, subscribe to their events, then
call `Start()`: the driver reads nothing earlier. All of this runs on the hub's owner. Dispose the `PreparedTransport`
there to end the connection, also if attaching a channel throws.

```csharp
// Provider accepting TCP connections.
using var server = new TcpServer(hub, endpoint, transport =>
{
    var calculator = new CalculatorChannel(transport, router);
    transport.OnShutdown += transport.Disconnect;
});
server.Start();
```

`TcpServer` accepts sockets on a background thread. On the hub it prepares a transport for each, invokes the callback
and starts the transport. If the callback throws, it closes that connection and rethrows. Disposing `TcpServer` stops
new accepts and closes sockets still waiting for the hub without invoking the callback. Accepted transports stay open
until the peer disconnects, the application calls `Transport.Disconnect()` or the hub stops. The example disconnects
once the last channel has closed and its output is written.

```csharp
// Client over TCP. ConnectAsync can complete on any thread.
var driver = await ClientStreamDriver.ConnectAsync("localhost", 4000, cancellation);
hub.Post(() =>
{
    var owner = driver.Prepare(hub, security: security);
    owner.Transport.OnShutdown += owner.Dispose;
    var user = new UserChannel(owner.Transport, router);
    owner.Start();
});
```

The READMEs of the drivers show the other transports and who owns their connections.

### Both roles on one transport

A driver grants `DriverRoles.Client`, `DriverRoles.Provider` or both, and a channel whose role is missing throws
`InvalidOperationException`. The `Prepare` methods and factories of the role packages grant one role. To attach channels
of both:

| Transport | Call |
|---|---|
| Stream | `StreamDriver.CreateFromTcpClient`, `CreateFromStream` or `CreateFromStdio` with `DriverRoles.Client \| DriverRoles.Provider` |
| WebSocket | `connection.Prepare(hub, new[] { WebSocketConnector.Attachment, WebSocketProvider.Attachment })` |
| Port | `port.Prepare(hub, ClientWorkerDriver.Attachment, ProviderWorkerDriver.Attachment)` |

An HTTP transport has one role. In every case each peer can initiate the requests that its protocol declares.

### Channel constructors

Generated client constructors take `transport`, the opening payload when the protocol declares one (for example,
`new MemberChannel(transport, new Credentials(user, token))`), a router when the local peer declares handlers, and
optional `ClientOptions`. Provider constructors take `transport`, a router and optional `ProviderOptions`. Both options wrap
`ChannelOptions`, which converts to either implicitly. When a protocol declares `ack` or `refusal` payloads, the
generated client channel exposes typed `Ack` and `Denial` properties alongside `ClientChannel.VersionRefusal`.

### Typed exchanges, streams, cancellation, and reasons

Both `ClientChannel` and `ProviderChannel` inherit the shared exchange operations on `DuplexChannel`. Either peer can
initiate calls declared in its outbound direction, and both directions can have the same numeric exchange ID active
simultaneously.

**Call shapes.**

- **Unary (`Task<TResult>`):** generated `*Async(message, cancellation)` methods call `CallAsync<TResult>`. Messages
  with a declared failure return `CallResult<T, TFailure>` (`IsFailure`, `Value`, `Failure`, created with
  `CallResult<T, TFailure>.CreateSuccess` or `.Fail`). Pre-commit validation, version, admission, and channel-end errors
  fault the returned `Task`; synchronous notification `Send` throws `ChannelException` directly.
- **Response stream (`IDownload<TStart, TItem, TResult>`):** exposes `Task<TStart> Start`,
  `ValueTask<StreamItem<TItem>> ReadAsync()`, `Task<TResult> Result`, and `IDisposable`. `ReadAsync()` returns items
  with `HasValue == true` until stream completion (`HasValue == false`), when `Result` holds the terminal value. A
  declared failure, even after the stream starts, settles `Result` and ends items; when a declared failure arrives
  before `Start`, `Start` faults with `InvalidOperationException`.
- **Request stream (`IUpload<TItem, TEnd, TResult>`):** exposes `IStreamWriter<TItem, TEnd> Writer` (`WriteAsync(item)`,
  `FinishAsync(end = default)`), `Task<TResult> Result`, and `IDisposable`. `WriteAsync` waits for stream credit and
  transport capacity before committing. Writing or finishing after `FinishAsync` faults with
  `InvalidOperationException`. The terminal `Result` can arrive before `FinishAsync`.
- **Bidirectional stream (`IDuplexCall<TRequestItem, TRequestEnd, TStart, TResponseItem, TResult>`):** extends
  `IDownload<TStart, TResponseItem, TResult>` and adds `IStreamWriter<TRequestItem, TRequestEnd> Writer`. `Unit` stands
  for an omitted start or end payload.
- **Single pending stream operation:** each `IStreamReader`, `IStreamWriter`, and `IResponseWriter` permits one pending
  operation at a time (`FinishAsync` shares the write slot). Overlapping calls fault with `InvalidOperationException`.
- **Inbound handlers (`Router`):** generated routers declare virtual `ValueTask<TResult>` handlers taking
  `(message, IRequestContext<TResult>)`, plus `IStreamReader<TItem, TEnd>` and/or `IResponseWriter<TStart, TItem>` when
  the message declares streams. Default handlers throw `UnhandledRequestException`, rejecting the request with
  `ErrorCode.UnhandledMessage`. For response streams with a declared start, call `writer.StartAsync(start)` once before
  `WriteAsync` and await all writes before returning the terminal value.
- **Capacity-aware responses (`IRequestContext<TResult>.RespondWith`):** `context.RespondWith(Func<TResult> build)`
  claims the exchange's single builder slot, waits for transport capacity, and runs `build` on the hub owner when
  capacity is available. Calling `RespondWith` twice or after the exchange ends faults with `ChannelException`
  (`ErrorCode.Cancellation`).

**Cancellation and deadlines.**

- Cancelling the `CancellationToken` passed to a call or disposing `IDownload`, `IUpload`, or `IDuplexCall` cancels the
  outbound exchange. An unsent queued call is removed locally without sending `Cancel`. A committed call settles its
  local `Start`, `ReadAsync`, `Writer`, and `Result` tasks as canceled (`OperationCanceledException`), queues a `Cancel`
  frame, and keeps its wire ID reserved until the peer's terminal frame or teardown.
- An incoming `Cancel` frame immediately claims the inbound request's terminal outcome, cancels
  `IRequestContext.Cancellation`, stops its stream handles, and emits one `ErrorCode.Cancellation` rejection.
  Undispatched handlers are skipped, and late handler completions or a `Cancel` arriving after terminal commit are
  ignored.
- Per-exchange deadlines (`Deadlines`, from message or flavour timeout) reset on activity and pause while waiting for
  response credit. Caller expiry cancels the exchange and faults local tasks with `ChannelException`
  (`ErrorCode.Timeout`); receiver expiry rejects with `ErrorCode.Timeout`.

**Error kinds and reasons.**

`ChannelException` exposes `Kind` (`ChannelExceptionKind`), `Code` (`ErrorCode`), and optional `Violation` (field `Path`
and `Requirement`: `MinLength`, `MaxLength`, `Minimum`, `Maximum`, `Pattern`):

| `ChannelExceptionKind` | Meaning | Typical `ErrorCode` values |
|---|---|---|
| `Rejection` | Protocol or peer rejection of an operation or request | `UnhandledMessage`, `MalformedMessage`, `Invalid` (with `Violation`), `Overload`, `Timeout`, `Cancellation`, `HandlerFailure`, `UnsupportedVersion`, `Busy`, `Denial` |
| `Unavailable` | Message belongs to a newer minor than negotiated, or transport has already ended for strategy registration | `UnsupportedVersion` |
| `ChannelEnd` | Channel closed or transport disconnected | `ClosedChannel`, `ConnectionLoss`, `Timeout`, `Insecure`, `Overload`, `VersionMismatch`, `Denial`, `MalformedMessage` |

Local `CancellationToken` cancellation and handle `Dispose()` settle tasks as canceled (`OperationCanceledException`),
separate from peer rejections (`ChannelException`).

**Thread and owner rules.**

- **Hub owner required:** `Hub` pins ownership to the constructing thread (manual hub) or the thread created by
  `Hub.Start` (call `Start` before creating transports). `Transport.Prepare`, `PreparedTransport.Start` and `Dispose`,
  `Transport` methods (`Disconnect`, `CloseAll`, `RegisterStrategy`), `DuplexChannel` construction, `Send`,
  `SendPrompt`, `Close`, `RunHealthCheck`, starting calls (`CallAsync`, `Upload`, `Download`, `StartDuplex` and
  generated wrappers), delivery methods (`BindDelivery`, `OfferDelivery`, `InvalidateDelivery`, `FlushDelivery`), and
  router entry run on the hub owner. Off-owner calls throw `InvalidOperationException`.
- **Callable from any thread:** `Hub.Post`, `Transport.PostDisconnect`, `StreamDriver.Abort`, `CancellationToken`
  cancellation, `IDownload` / `IUpload` / `IDuplexCall` `Dispose`, `IStreamReader.ReadAsync`, `IStreamWriter.WriteAsync`
  / `FinishAsync`, `IResponseWriter.StartAsync` / `WriteAsync`, and `IRequestContext.RespondWith`. Off-owner stream and
  builder operations claim their single slot atomically and post once to the hub; public `Task` continuations run
  asynchronously outside hub transitions and locks. Once `Hub.Stop` or `Hub.StopAsync` begins, new application posts are
  refused and settle as `ChannelExceptionKind.ChannelEnd` (`ErrorCode.ClosedChannel`). Cancellation and the responses of
  running handlers are still accepted until the hub has run the tasks before the stop. Calls and requests still open at
  the end of the stop settle the same way on the hub owner, which also cancels `IRequestContext.Cancellation`.

**Usage sample (calculator major 1).**

Using generated bindings from `calculator` major 1 (matching `scripts/packages/nuget/Plugin/Arithmetic.cs` and
`CalculatorProbe.cs`):

```csharp
// Provider router handling unary, declared-failure, download, and upload calls.
sealed class Arithmetic : CalculatorRouter
{
    public override ValueTask<long> HandleAdd(Add message, IRequestContext<long> context) =>
        new(message.A + message.B);

    public override ValueTask<CallResult<Quotient, DivisionFailure>> HandleDivide(
        Divide message,
        IRequestContext<CallResult<Quotient, DivisionFailure>> context
    ) =>
        message.Divisor == 0
            ? new(CallResult<Quotient, DivisionFailure>.Fail(DivisionFailure.ByZero))
            : new(
                CallResult<Quotient, DivisionFailure>.CreateSuccess(
                    new Quotient.Exact(message.Dividend / message.Divisor)
                )
            );

    public override async ValueTask<ulong> HandleCount(
        Count message,
        IRequestContext<ulong> context,
        IResponseWriter<Phase, uint> writer
    )
    {
        await writer.StartAsync(Phase.Active).ConfigureAwait(false);
        ulong total = 0;
        for (var value = 1u; value <= message.To; value++)
        {
            await writer.WriteAsync(value).ConfigureAwait(false);
            total += value;
        }
        return total;
    }

    public override async ValueTask<long> HandleSum(
        Sum message,
        IRequestContext<long> context,
        IStreamReader<long, Unit> reader
    )
    {
        long total = 0;
        while (true)
        {
            var item = await reader.ReadAsync().ConfigureAwait(false);
            if (!item.HasValue)
                return total;
            total += item.Value;
        }
    }
}

// On the hub owner after connection, start calls and stream between them.
Task<long> addition = user.AddAsync(new Add(20, 22), cancellation);
Task<CallResult<Quotient, DivisionFailure>> division = user.DivideAsync(new Divide(5, 0), cancellation);

using var count = user.Count(new Count(3), cancellation);
using var sum = user.Sum(new Sum(), cancellation);
// Stream reads and writes can run after await on any thread.
Phase phase = await count.Start.ConfigureAwait(false);
while (true)
{
    var item = await count.ReadAsync().ConfigureAwait(false);
    if (!item.HasValue)
        break;
    await sum.Writer.WriteAsync(item.Value).ConfigureAwait(false);
}
await sum.Writer.FinishAsync().ConfigureAwait(false);
ulong countTotal = await count.Result.ConfigureAwait(false);
long sumTotal = await sum.Result.ConfigureAwait(false);
```

## Security

`Typeport.Duplex.Security` encrypts transports with the Noise handshake of [`SPEC.md`](../SPEC.md#security), compatible
with the Rust and TypeScript cores for both `SecurityRole.Initiator` and `SecurityRole.Responder`:

```csharp
var security = new NoiseSecurity(
    SecurityRole.Responder,
    identity,
    NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey)
);
using var server = new TcpServer(hub, endpoint, accept, security);
```

- `identity` is a 32-byte Ed25519 secret; `NoiseSecurity.DerivePublicKey` returns the public key that peers check.
- Without `verify`, any peer can connect: the transport is encrypted without peer authentication.
- `signsBatches: true` signs each batch. Both peers must enable it.
- One `NoiseSecurity` serves any number of connections. `Transport.Prepare`, the `Prepare` methods of the drivers and
  the options or constructors of the listeners take one.

Endpoint attachment checks transport security before exposing the route; a channel whose protocol requires more security
or batch signing than its transport provides closes as `Insecure` when it starts.

The hub's thread encrypts and decrypts, so large messages delay its other connections. `Typeport.Duplex.Transport` has
no cryptography dependency; another `ITransportSecurity` can supply the encryption. It must also implement
`IBatchOverhead`, the number of bytes that sealing adds, for a driver with `IRecordCapacity`, which all
drivers listed above have. Otherwise the transport ends as `Insecure`.

### TLS

To encrypt a byte stream with TLS, authenticate a `System.Net.Security.SslStream` and pass it to `CreateFromStream` of
`ClientStreamDriver` and `ProviderStreamDriver`. For HTTP and WebSockets use an `https` or `wss` address and configure
TLS in the provider's host. The channel has no visibility into encryption below its transport, so protocols that declare
`security` still close as `Insecure`.

## Runtime API

A `Hub` runs a thread's transports and channels. Their work runs as hub tasks, and each task's writes form one batch per
transport. Other threads submit work with `Hub.Post`.

- `Hub.Start` runs the hub on its own thread.
- `Hub.RunReadyWork` runs due work on the thread that constructed the hub; tests use it with a manual clock.
- `Hub.RunReadyWork(maxTasks, budget)` limits a turn, for example to 1 ms per frame of a game. Each task and each
  message counts toward `maxTasks`. A task that has started can exceed the budget.
- `Hub.Stop` runs accepted tasks before stopping. `Hub.StopAsync(final)` runs `final` and discards ordinary posts still
  queued after it. A manual hub runs `final` before returning. Both stop methods settle open exchanges. To notify the
  peer, close the channels before stopping the hub.
- Once either begins, the hub refuses new transports and channels with an `InvalidOperationException`. A `TcpServer`
  stops listening and closes the clients it hasn't opened. Every transport still open ends before the stop
  completes, which raises its channel events. Drivers can call `IDriverReceiver.PostDisconnect()` from any thread,
  including a `StopToken` callback. Accepted disconnects and awaited operations survive `StopAsync`. Once cleanup
  closes, `PostDisconnect` returns `false`. A host can also disconnect its transports directly in `final`.

Create transports and drivers and use their channels on the hub's owner: the constructing thread, or the thread of
`Hub.Start`. Call `Hub.Start` before creating a transport.

A transport applies a batch's control frames and handles its messages for up to 1 ms or 1024 messages. The hub
handles the remaining messages in later tasks, alternating between its transports. Due timers run between tasks, so
sustained traffic can't delay health checks indefinitely.

When you close an active channel locally, `OnEnd` runs before its final `Close` frame is queued and `OnClose` after it.
The driver can still have to write the frame, so disconnect in `Transport.OnShutdown`. No event confirms receipt by the
peer.

On clean EOF between records, `StreamDriver` calls `IDriverReceiver.PostEndOfStream()`. This ends input and output. A
channel that has already received a matching `Close` delivers earlier complete notifications and responses on its usual
turns before reporting the peer's reason. Other channels disconnect immediately. `OnShutdown` follows the last channel.
`Transport.Disconnect()`, `StreamDriver.Abort()`, `StreamDriver.Dispose()`, a truncated record, an I/O failure or a hub
stop can discard pending work. Wait for `OnShutdown` before disconnecting to let these deliveries finish.

A channel's synchronous `Send` throws a `ChannelException` with `ErrorCode.Overload` once 16 MiB await transmission and
does not buffer rejected frames. Within a router's method, the hub catches that exception and drops the message; a task
passed to `Hub.Post` must catch it. A driver that queues batches implements `IQueuingDriver` so its unwritten bytes
count toward the 16 MiB limit.

The transport submits one record at a time and keeps later output queued until the driver completes it. `StreamDriver`
prefixes each batch with a varuint length header, writes small batches directly when the TCP socket polls writable, and
passes other batches to a per-connection writer thread so a stalled peer cannot block sibling connections.

`StreamDriver` stops reading while 8 records or 256 KiB await the hub. An incomplete record counts toward the byte
limit; the final socket read can add up to 64 KiB. A larger record can enter an empty window alone. The driver
temporarily holds both the input buffer and the copied record, then shrinks the buffer.

The transport also pauses reading above 4,096 ready messages and resumes below 1,024. While that limit pauses reads and
the transport writer is at capacity, an unstarted unary request at the head of dispatch is rejected with
`ErrorCode.Overload`, preventing deadlock while preserving earlier notification order.

Queued messages keep the records they arrived in. Reads pause once the ready messages keep more than 1 MiB of records,
and resume below 256 KiB. This pause never rejects a request. It ends while dispatch waits for write capacity and
ignores messages behind an incomplete fragment, as both can depend on further input. Once more than 256 KiB of records
accumulate in either queue, messages that use at most half of their record are copied out of it.

`ChannelOptions` configures per-channel limits: `MaxQueue` (default 2,048), `MaxPending` (16,384), `MaxIncoming`
(16,384), `MaxActive` (8,192), `MaxMessage` (64 MiB), `StreamWindow`, `SkipValidation`, and `Codec`.

`StreamDriver.Dispose` disconnects the transport, then closes the stream after writing the record already submitted, or
after 5 seconds. Output still queued in the transport is lost. `StreamDriver.Abort` closes the stream immediately from
any thread, even after `Dispose`; on the hub's owner the transport has ended when `Abort` returns, while other threads
post the disconnect. Socket streams interrupt blocked I/O promptly; other streams close on a thread-pool thread so the
hub never blocks. Stopping the hub disposes its drivers. If `Prepare` throws, it closes the supplied stream. A stream
exception on a driver thread ends the transport with `ConnectionLoss`.

`Transport.OnShutdown` reports that the last channel has closed and the driver has written the final record, or that the
transport has ended. An untracked driver, such as HTTP, has only accepted the final record by then. To shut down in
order, close the channels, disconnect on `OnShutdown`, then stop the hub. If no more time remains, call `Abort` in the
action passed to `Hub.StopAsync`.

The cross-language scheduling and batching contract is defined in [`SPEC.md`](../SPEC.md#runtime).

### Custom drivers

Implement `IDriver` and pass the driver to `Transport.Prepare`. A driver serves one connection and one transport.

- **Declarations:** `Name` selects the protocol's [flavour](../../../docs/protocols.md#flavours-and-security). `Roles`
  and `Capabilities` decide which channels can attach. `WriteCompletion` is `Tracked` or `Untracked`. The transport
  reads them once, during `Prepare`.
- **`Start(receiver)`:** begin reading only here. Pass each record to `IDriverReceiver.Receive` on the hub's owner; the
  transport takes ownership of the array.
- **`Submit(record, sequence)`:** a tracked driver returns `Submission.Complete` once it has written the record, or
  `Submission.Pending` and later calls `IDriverReceiver.CompleteWrite(sequence)` exactly once, from any thread. An
  untracked driver returns `Submission.Untracked`. `Submission.Fail` ends the transport, which never submits a record
  twice.
- **End:** call `PostEndOfStream` after a clean end between records, or `PostDisconnect` with a `FailureCategory`.

An `IOException`, `SocketException`, `TimeoutException` or `InvalidOperationException` that `Submit` itself throws
disconnects the transport. Exceptions of nested application callbacks propagate to the caller. Multi-step cleanup runs
every step before rethrowing callback, strategy, or driver failures (wrapping multiple failures in
`AggregateException`).

Optional interfaces:

| Interface | Effect |
|---|---|
| `IQueuingDriver` | `QueuedBytes` counts toward the 16 MiB limit |
| `IRecordCapacity` | Reports the space and the maximum for one record, so that the transport waits or fragments a batch |
| `IWriteNotifications` | Promises one `IDriverReceiver.ResumeWrites` call when capacity may be available; otherwise blocked writes retry after 10 ms |
| `IReadControl` | Lets the transport pause and resume reading |
| `IStreamWindow` | Default stream receive window if neither `ChannelOptions.StreamWindow` nor a flavour sets one; otherwise 4,096 items. Streams buffer at most 1 MiB of items and replenish credit at half the window |
| `IFailureReports` | Declares that every failed write is reported, so that transport metrics can count them |

[.NET threads and exceptions](../../../docs/duplex-flow-control.md#net-threads-and-exceptions) describes mailbox
locking, frame transactions and ownership.

## Generated code

`typeport generate cs`, or the `TypeportProtocol` items of `Typeport.Tools`
([generation.md](../../../docs/generation.md)), generates client and provider modules of a
[protocol definition](../../../docs/protocols.md) (`Calculator.Client.g.cs` in `{Namespace}.Client` and `Calculator.Provider.g.cs`
in `{Namespace}.Provider`) with the `libs/duplex/rs/duplex-cs` crate, using the same resolved plan as the TypeScript
generator. A protocol target sets `role = "client"` or `role = "provider"`. Output includes:

- Types and their binary codecs.
- Messages, handshake payload descriptors (`PayloadType`) when declared, the protocol's `ProtocolDefinition` and its
  `ProtocolBinding`, which adds the codecs.
- A role router deriving from `Router` (when the peer handles inbound messages), or from `ProviderRouter` for a provider
  with a declared handshake, with virtual notification handlers, virtual `HandleOpen` for provider handshakes, and
  virtual `ValueTask<TResult>` request handlers receiving `IRequestContext<TResult>` plus `IStreamReader` and/or
  `IResponseWriter` for streams.
- A role channel deriving from `ClientChannel` or `ProviderChannel` with typed constructors, `Send` methods for outbound
  notifications, `Ack` and `Denial` properties on clients with declared handshakes, and typed request methods (`*Async`
  returning `Task<TResult>`, `IDownload`, `IUpload`, and `IDuplexCall`).
- Tag and field metadata for routing and conversion without reflection.
- Assembly contract attributes (`GeneratedCode_1_0` together with `GeneratedClientCode_1_0` or
  `GeneratedProviderCode_1_0`).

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

`MessageType.Create` and `StructType.Create` construct values from field values. `FieldType.Get` reads a field from an
existing value.

### Regenerating checked-in code

The crate that owns a protocol writes its C# from a generator test. Run the listed command from the repository root:

| Generated files | Command |
|---|---|
| `duplex-core/src/Definition.g.cs` and `duplex-transport/src/Codecs.g.cs` from `libs/duplex/core` | `UPDATE_CS=1 cargo test -p duplex-channel --test main cs::` |
| `duplex-test-support/src/Generated/*.g.cs` for client and provider bindings of `calculator`, `hooks`, `login`, `measure`, `sensor` (from `tags`), `tracking`, and `vault`, plus the `layouts`, `releases`, and `units` schemas | `UPDATE_CS=1 cargo test -p duplex-channel --test main cs::` |

`DUPLEX_DOTNET` in the root [`.cargo/config.toml`](../../../.cargo/config.toml) selects the output folder.

## Including the core in a Unity plugin

Unity loads one assembly per plugin, so a plugin compiles the libraries into its own assembly. From NuGet, reference the
source packages of the roles and drivers it uses, at the same version. Their dependencies follow. A plugin that encrypts
also references `Typeport.Duplex.Security.Sources` and ships `BouncyCastle.Cryptography.dll`.

```xml
<PackageReference Include="Typeport.Duplex.Client.Sources" Version="<version>" />
<PackageReference Include="Typeport.Duplex.Client.Driver.Stream.Sources" Version="<version>" />
```

From a checkout of this repository, compile the source folders directly. This is the set of a client over TCP; for a
provider, use the `duplex-provider*` folders of the same names. Exclude `src/Desktop/` of the HTTP and WebSocket
provider drivers, both worker drivers and `duplex-transport-worker`. `$(Typeport)`, the repository root, is defined by the root
`Directory.Build.props`:

```xml
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-core/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-core/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-core/src/bin/**" LinkBase="duplex/core" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-transport/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-transport/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-transport/src/bin/**" LinkBase="duplex/transport" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-channel/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-channel/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-channel/src/bin/**" LinkBase="duplex/channel" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-client/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-client/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-client/src/bin/**" LinkBase="duplex/client" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-client-strategy/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-client-strategy/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-client-strategy/src/bin/**" LinkBase="duplex/client-strategy" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-client-strategy-batch/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-client-strategy-batch/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-client-strategy-batch/src/bin/**" LinkBase="duplex/client-strategy-batch" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-client-driver-stream/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-client-driver-stream/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-client-driver-stream/src/bin/**" LinkBase="duplex/client-driver-stream" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-transport-stream/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-transport-stream/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-transport-stream/src/bin/**" LinkBase="duplex/transport-stream" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-strategy/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-strategy/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-strategy/src/bin/**" LinkBase="duplex/strategy" />
<Compile Include="$(Typeport)libs/duplex/dotnet/duplex-strategy-batch/src/**/*.cs" Exclude="$(Typeport)libs/duplex/dotnet/duplex-strategy-batch/src/obj/**;$(Typeport)libs/duplex/dotnet/duplex-strategy-batch/src/bin/**" LinkBase="duplex/strategy-batch" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-core/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-core/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-core/src/bin/**" LinkBase="typecast/core" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-binary/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-binary/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-binary/src/bin/**" LinkBase="typecast/binary" />
<Compile Include="$(Typeport)libs/typecast/dotnet/typecast-stream/src/**/*.cs" Exclude="$(Typeport)libs/typecast/dotnet/typecast-stream/src/obj/**;$(Typeport)libs/typecast/dotnet/typecast-stream/src/bin/**" LinkBase="typecast/stream" />
<Compile Include="$(Typeport)libs/typedef/dotnet/typedef-core/src/**/*.cs" Exclude="$(Typeport)libs/typedef/dotnet/typedef-core/src/obj/**;$(Typeport)libs/typedef/dotnet/typedef-core/src/bin/**" LinkBase="typedef/core" />
```

## Tests

Each library with tests has them in `duplex-*/tests`. From the repository root, run one project or all:

```sh
dotnet test --project libs/duplex/dotnet/duplex-client/tests/Typeport.Duplex.Client.Tests.csproj

for project in libs/duplex/dotnet/duplex-*/tests/*.csproj; do dotnet test --project "$project" || break; done
```

| Project | Coverage |
|---|---|
| `duplex-core/tests` | Descriptors and wire definitions |
| `duplex-transport/tests` | Hub, scheduling, preparation of batches, write completion, capacity, read pressure, wire codecs and `libs/duplex/fixtures/batches.json` |
| `duplex-channel/tests` | `libs/duplex/fixtures/binary.json`, tags, exchanges, streams, driver startup and shutdown, and output under pressure |
| `duplex-client/tests`, `duplex-provider/tests` | Opening, acceptance, refusal, lifetime and monitoring of each role; the provider project also replays the unsecured scenarios |
| `duplex-{client,provider}-strategy*/tests` | Message catalogs, sessions, ordered sends and typed snapshots of each role |
| `duplex-strategy-batch/tests`, `duplex-strategy-snapshot/tests` | `BatchPlanner` and `Snapshots` |
| `duplex-transport-{stream,http,websocket,worker}/tests` | The I/O that the drivers of both roles share |
| `duplex-{client,provider}-driver-*/tests` | Connecting and serving each transport. The two stream driver projects also run against Rust peers, which needs `cargo` |
| `duplex-security/tests` | Noise fixtures, tampering, replay and identity checks, and the security scenarios |
| `duplex-metrics-*/tests`, `duplex-event-log/tests` | Collectors and readers |
| `duplex-example-export/tests` | Sampling and export |

`ScenarioManifest` in `duplex-test-support` accounts for all 104 files in `libs/duplex/scenarios`: 95 scenarios are
intended for .NET (46 client and 49 provider; 89 unsecured in `duplex-provider/tests` and 6 security scenarios in
`duplex-security/tests`), and 9 `migration` scenarios are explicitly deferred because the .NET provider serves its own
major.
