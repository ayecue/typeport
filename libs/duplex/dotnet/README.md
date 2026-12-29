# Duplex for .NET

[Generated code](#generated-code) · [Packages](#packages) · [Limits](../README.md#connections-and-limits) · [Specification](../SPEC.md)

## Packages

Reference `Typeport.Duplex.Client`, `Typeport.Duplex.Provider` or both. They share `Typeport.Duplex.Channel`, `Typeport.Duplex.Transport` and `Typeport.Duplex.Core`. Add the driver for each local role. Package names below use the `Typeport.Duplex.` prefix.

| Transport | Client | Provider |
|---|---|---|
| TCP, standard I/O, other streams | [Client.Driver.Stream](duplex-client-driver-stream/README.md) | [Provider.Driver.Stream](duplex-provider-driver-stream/README.md) |
| HTTP, binary streaming, SSE | [Client.Driver.Http](duplex-client-driver-http/README.md) | [Provider.Driver.Http](duplex-provider-driver-http/README.md) |
| WebSockets | [Client.Driver.WebSocket](duplex-client-driver-websocket/README.md) | [Provider.Driver.WebSocket](duplex-provider-driver-websocket/README.md) |
| Ports and child processes | [Client.Driver.Worker](duplex-client-driver-worker/README.md) | [Provider.Driver.Worker](duplex-provider-driver-worker/README.md) |
| [Keyed snapshots](../README.md#delivery) | [Client.Strategy.Snapshot](duplex-client-strategy-snapshot/README.md) | [Provider.Strategy.Snapshot](duplex-provider-strategy-snapshot/README.md) |

Libraries target `netstandard2.1`. The HTTP and WebSocket provider drivers, worker drivers and worker transport also target `net10.0` for ASP.NET Core or process support. Keep both roles and Core at the same version (`TPD001`). Choose one of assembly or source references per library (`TPD002`).

## Roles and scope

A `Hub` runs channel transitions, router entry, timers and transport writes. Run `hub.Start()` before preparing transports for a dedicated thread, or drive a manual hub on its constructing thread with `hub.RunReadyWork()`. `RunReadyWork(maxTasks, budget)` bounds a turn; a running task can exceed the budget.

On the hub owner, prepare the driver, attach channels and event handlers, then call `Start()`. `TcpServer` invokes its callback on that thread before starting each accepted transport:

```csharp
using var server = new TcpServer(hub, endpoint, transport =>
{
    var calculator = new CalculatorChannel(transport, calculatorRouter);
    transport.OnShutdown += transport.Disconnect;
});
server.Start();
```

Disposing the server stops accepts. Connections already started continue until disconnect or hub shutdown. A client can finish connecting on another thread, so post setup to the hub:

```csharp
var driver = await ClientStreamDriver.ConnectAsync("localhost", 4000, cancellation);
var posted = hub.Post(() =>
{
    var owner = driver.Prepare(hub);
    try
    {
        var user = new UserChannel(owner.Transport, userRouter);
        owner.Transport.OnShutdown += owner.Dispose;
        owner.Start();
    }
    catch
    {
        owner.Dispose();
        throw;
    }
});
if (!posted) driver.Dispose();
```

`Transport.Prepare(hub, driver, options, security)` takes ownership of the driver. Dispose the returned `PreparedTransport` on the owner thread. For HTTP, match `HttpMode.LongPoll`, `Events` or `Stream` on both ends. See the [receive cursor rule](../../../docs/duplex-flow-control.md#http-receive-cursor).

### Both roles on one transport

Role drivers allow their own channels. An unsupported role throws `InvalidOperationException`. For mixed connections use the shared transport factories:

| Transport | Configuration |
|---|---|
| Stream | `StreamDriver.CreateFromTcpClient`, `CreateFromStream` or `CreateFromStdio` with `DriverRoles.Client \| DriverRoles.Provider` |
| WebSocket | `connection.Prepare(hub, new[] { WebSocketConnector.Attachment, WebSocketProvider.Attachment })` |
| Worker port | `port.Prepare(hub, ClientWorkerDriver.Attachment, ProviderWorkerDriver.Attachment)` |

HTTP accepts one local role. Either peer can initiate requests. Relays and public `drain` are unavailable in .NET.

### Typed exchanges, streams, cancellation, and reasons

Start calls on the hub owner. For example, with the [calculator major 1 client](duplex-test-support/src/Generated/Calculator.Client.g.cs), the stream operations can continue on any thread after `await`:

```csharp
var addition = user.AddAsync(new Add(20, 22), cancellation);
using var count = user.Count(new Count(3), cancellation);
using var sum = user.Sum(new Sum(), cancellation);

var phase = await count.Start;
while (true)
{
    var item = await count.ReadAsync();
    if (!item.HasValue) break;
    await sum.Writer.WriteAsync(item.Value);
}
await sum.Writer.FinishAsync();
var sumTotal = await sum.Result;
var countTotal = await count.Result;
var additionResult = await addition;
```

| Operation | Contract |
|---|---|
| `Send`, `SendPrompt` | Synchronous notifications. A full destination throws `ChannelException` with `Overload`. Refused sends leave no retry queue. |
| `*Async` | `Task<TResult>` faults on admission or protocol errors. A declared failure returns `CallResult<T, TFailure>`; inspect `IsFailure` before `Value` or `Failure`. |
| `IDownload` | Await `Start`, read until `HasValue` is false, then await `Result`. A declared failure before start faults `Start` with `InvalidOperationException` and settles `Result`. |
| `IUpload` | Await `Writer.WriteAsync` for each item and `Writer.FinishAsync(end)` once. `Result` may arrive before finishing. |
| `IDuplexCall` | Combines download and upload. `Unit` represents an omitted start or end value. |

For a sequence of items, await `WriteAllAsync(items)` on the request or response writer. Each reader or writer allows one pending operation. Start and finish share the corresponding write slot. Overlap or writing after finish faults with `InvalidOperationException`.

Handlers return `ValueTask<TResult>`. Call `IResponseWriter.StartAsync` once for a declared start, await writes and return the terminal value. For a large response, return `context.RespondWith(() => build())` once. The hub runs the builder when capacity becomes available. See the [provider router](../../../tests/packages/nuget/Plugin/Arithmetic.cs) and [bidirectional example](../../../tests/packages/nuget/Plugin/CalculatorProbe.cs).

Cancel a token or dispose the call handle to cancel outstanding operations locally (`OperationCanceledException`). Handlers observe `IRequestContext.Cancellation`. Peer rejection, unavailable operations and channel termination use `ChannelException.Kind` (`Rejection`, `Unavailable`, `ChannelEnd`). Inspect `Code` and, for `Invalid`, `Violation`. Expiry faults with `Timeout`. See [cancellation and deadlines](../SPEC.md#messages-and-streams).

## Thread ownership and shutdown

- **Hub owner:** create channels, start calls, send, close, run health checks, bind or submit snapshots, register strategies, start and dispose transports. Use `Hub.Post` from other threads.
- **Any thread:** read or write stream items, cancel, dispose exchange handles, call `RespondWith`, `Transport.PostDisconnect` or `StreamDriver.Abort`. Public task continuations can change threads.
- **Graceful shutdown:** close channels, disconnect on `Transport.OnShutdown`, then stop the hub. `OnEnd` reports session end; providers may listen again. `OnClose` is terminal. `OnShutdown` follows the last channel and tracked writes, or transport failure. For untracked drivers it confirms handoff only. Clean EOF preserves earlier deliveries for channels with a matching `Close`.
- **Forced shutdown:** `StreamDriver.Dispose()` lets an already submitted write finish for up to five seconds. `Abort()` closes immediately. Either can discard transport output. `Hub.Stop()` runs accepted tasks; `StopAsync(final)` can discard ordinary posts still queued after `final`. Both refuse new channels and transports and settle remaining calls with `ClosedChannel`.

### Custom drivers

Implement [IDriver](duplex-transport/src/Driver/IDriver.cs). Preparation reads `Name` (protocol flavour), `Roles`, `Capabilities` and `WriteCompletion`. Provide 16 random bytes on request, including before `Start`. Install the receiver and enable replies before delivering input.

- `Receive` transfers a record array to the hub owner. Copy borrowed buffers first. Report clean EOF with `PostEndOfStream` and I/O failure with `PostDisconnect`.
- `Submit` takes ownership of one array. Return `Submission.Complete`, `Pending`, `Untracked` or `Fail` per the [completion contract](../SPEC.md#driver-completion). After `Pending`, `CompleteWrite(sequence)` can run on any thread. Invoke callbacks outside driver locks.
- Implement `IQueuedBytes` for unwritten bytes, `IRecordCapacity` for available and maximum record sizes, `IWriteNotification` for `ResumeWrites`, `IReadControl` for read pauses, `IStreamWindow` for a driver window and `IFailureReports` for complete write failure reporting.

If `Submit` itself throws `IOException`, `SocketException`, `TimeoutException` or `InvalidOperationException`, the transport disconnects with `ConnectionLoss`. It cannot retry a possibly partial write. Exceptions from nested application callbacks propagate. Shutdown runs the remaining cleanup callbacks and reports multiple failures in an `AggregateException`.

The [stream driver](duplex-transport-stream/README.md) pauses input at 8 records or 256 KiB awaiting the hub. A larger record can enter an empty window alone. See [dispatch limits](../../../docs/duplex-flow-control.md#input-and-dispatch).

## Security

Pass `NoiseSecurity` from `Typeport.Duplex.Security` to `Prepare` or to a listener:

```csharp
var security = new NoiseSecurity(
    SecurityRole.Responder, identity, NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey));
using var server = new TcpServer(hub, endpoint, accept, security);
```

Use `Initiator` on the other side. `identity` is a 32-byte Ed25519 secret; `NoiseSecurity.DerivePublicKey` derives its public key. Omit verification only for unauthenticated encryption. Enable `signsBatches` on both ends for signed batches.

TLS can protect a stream (`SslStream`), HTTP or WebSockets. A protocol declaring [Duplex security](../SPEC.md#security) also requires matching transport security or closes with `Insecure`. Custom `ITransportSecurity` implementations must supply `IBatchOverhead` for drivers using `IRecordCapacity`.

## Generated code

[Generate](../../../docs/generation.md) with `typeport generate cs` or `TypeportProtocol` items in `Typeport.Tools`. Each role has a namespace (`.Client` or `.Provider`), message types, codecs, `ProtocolDefinition`, `ProtocolBinding`, channel and any inbound router.

Client constructors take the transport, any declared handshake payload, a router when required and optional `ClientOptions`. Providers take the transport, router and optional `ProviderOptions`. Both accept `ChannelOptions` by implicit conversion. Set `Codec` for a custom `IPayloadCodec`.

For declared handshakes override `HandleHandshake` to return `ValueTask<HandshakeDecision<TAck, TDenial>>`. Unhandled handshakes and requests receive `UnhandledMessage`. Clients expose typed `Ack` and `Denial` when declared, plus `VersionRefusal` for version diagnostics.

### Migrations

Set [`migrations`](../../../docs/generation.md#typeporttoml) to `true`, `"automatic"` or `"manual"` to generate older major bindings in `.V{n}` namespaces and provider migration base classes. Use `"types"` for the bindings alone. In MSBuild, set `Migrations` on each `TypeportProtocol` item.

Subclass the generated migration and implement its abstract conversion hooks, or use `Typeport.Duplex.MigrationBuilder` from the `Typeport.Duplex.Provider` package. For per-connection state, use `Migration.CreatePerConnection(older, newer, context => new StatefulUpgrade(context))`. Register steps on `ProviderOptions.Migrations` in any order, including direct jumps such as `1 → 3`. Every path must reach the provider's major without cycles. Migrations support handshake payload conversion (`MigrateOpen`, `MigrateAck`, `MigrateRefusal`) and legacy message interception (`IsIntercepted`, `Intercept`).

### Tags

Read `Tags` on `ProtocolDefinition`, `MessageType`, `StructType`, `UnionType`, `VariantType`, `EnumType` and `MemberType`. Enum descriptors live on the generated codec. `Fields` exposes `FieldType` entries with tags and `Get`. Use `MessageType.Create` or `StructType.Create` to build values from fields. See [tag declarations](../../../docs/protocols.md#tags).

## Including the core in a Unity plugin

To compile Duplex into the plugin assembly, use [source packages](../../../docs/releasing.md#source-packages) at one version. For a TCP client:

```xml
<PackageReference Include="Typeport.Duplex.Client.Sources" Version="$(TypeportVersion)" />
<PackageReference Include="Typeport.Duplex.Client.Driver.Stream.Sources" Version="$(TypeportVersion)" />
```

For encryption add `Typeport.Duplex.Security.Sources` and ship `BouncyCastle.Cryptography.dll`. When compiling directly from a checkout exclude `Desktop`, `bin` and `obj` from the source trees.

See [monitoring](../../../docs/monitoring.md) for the optional `Typeport.Duplex.OpenTelemetry` adapter and [benchmarks](../../../bench/README.md) for performance tests.
