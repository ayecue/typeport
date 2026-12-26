---
rs/duplex-core: none
rs/duplex-transport: none
rs/duplex-tokio: none
rs/duplex-provider-tokio: none
rs/duplex-client-driver-http: none
rs/duplex-provider-driver-http: none
rs/duplex-transport-http: none
rs/duplex-client-driver-stream: none
rs/duplex-provider-driver-stream: none
rs/duplex-transport-stream: none
rs/duplex-client-driver-websocket: none
rs/duplex-provider-driver-websocket: none
rs/duplex-transport-websocket: none
rs/duplex-client-driver-worker: none
rs/duplex-provider-driver-worker: none
rs/duplex-transport-worker: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-client-driver-http: none
ts/@typeport/duplex-provider-driver-http: none
ts/@typeport/duplex-transport-http: none
ts/@typeport/duplex-client-driver-stream: none
ts/@typeport/duplex-provider-driver-stream: none
ts/@typeport/duplex-transport-stream: none
ts/@typeport/duplex-client-driver-websocket: none
ts/@typeport/duplex-provider-driver-websocket: none
ts/@typeport/duplex-transport-websocket: none
ts/@typeport/duplex-client-driver-worker: none
ts/@typeport/duplex-provider-driver-worker: none
ts/@typeport/duplex-transport-worker: none
dotnet/Typeport.Duplex.Core: none
dotnet/Typeport.Duplex.Core.Sources: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Http: none
dotnet/Typeport.Duplex.Client.Driver.Http.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Http: none
dotnet/Typeport.Duplex.Provider.Driver.Http.Sources: none
dotnet/Typeport.Duplex.Transport.Http: none
dotnet/Typeport.Duplex.Transport.Http.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Stream: none
dotnet/Typeport.Duplex.Client.Driver.Stream.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Stream: none
dotnet/Typeport.Duplex.Provider.Driver.Stream.Sources: none
dotnet/Typeport.Duplex.Transport.Stream: none
dotnet/Typeport.Duplex.Transport.Stream.Sources: none
dotnet/Typeport.Duplex.Client.Driver.WebSocket: none
dotnet/Typeport.Duplex.Client.Driver.WebSocket.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.WebSocket: none
dotnet/Typeport.Duplex.Provider.Driver.WebSocket.Sources: none
dotnet/Typeport.Duplex.Transport.WebSocket: none
dotnet/Typeport.Duplex.Transport.WebSocket.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Worker: none
dotnet/Typeport.Duplex.Client.Driver.Worker.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Worker: none
dotnet/Typeport.Duplex.Provider.Driver.Worker.Sources: none
dotnet/Typeport.Duplex.Transport.Worker: none
dotnet/Typeport.Duplex.Transport.Worker.Sources: none
---

**Custom drivers in Rust and TypeScript:** implement `submit(batch, sequence)` and return a `Submission`. Rust drivers declare `const COMPLETION: CompletionMode`; TypeScript drivers set `writeCompletion` (default `WriteCompletion.Untracked`). Tracked drivers return `Submission::Complete` in Rust or `Submission.COMPLETE` in TypeScript for synchronous success. After returning a pending result, report success exactly once with `WeakTransport::complete_write(sequence)` or `Receiver.completeWrite(sequence)`, or end the transport on failure. Transports ignore stale sequences and close on premature completion.

**Failure reporting:** `FailureCategory` distinguishes read, write, flush, framing and security failures. Only failed writes count toward submission failures. Exclude refusals, peer disconnects and failed flushes. Tracked Rust drivers that report failed writes with `WeakTransport::fail_write(sequence, FailureCategory::Write)` can enable `Driver::REPORTS_WRITE_FAILURES`. In .NET, implement `IFailureReports` if the driver reports every failed write by returning `Submission.Fail(reason, FailureCategory.Write)` or by disconnecting its `IDriverReceiver` with `FailureCategory.Write`.

**TypeScript write failures:** return `Submission.fail(reason, 'write')` for a synchronous write failure. If a write fails after `Submission.PENDING`, call `receiver.handleDisconnect(reason, 'write')`. Return `Submission.fail(reason)` for a refusal. Set `reportsSubmissionFailures` to `true` if the driver reports every write failure. With this opt-in, the transport also counts exceptions thrown directly by `submit` as write failures. Otherwise `submissionFailures` is `undefined` in metrics.

**TypeScript drivers and scheduling:** choose `@typeport/duplex-client-driver-*` or `@typeport/duplex-provider-driver-*` for HTTP, streams, WebSockets or workers. Each pair shares its `@typeport/duplex-transport-*` package. Node providers can serve HTTP requests and WebSocket upgrades. For custom drivers, call `Transport.prepare(driver, { scheduler })` from `@typeport/duplex-transport`, attach channels to the returned `owner.transport`, then call `owner.start()` once. Omit `scheduler` to use `RuntimeScheduler`.

**TypeScript workers:** use `ClientWorkerDriver` or `ProviderWorkerDriver` to adopt a message port or connect to a worker. Receive transferred ports with `WorkerBootstrap.accept` or `WorkerBootstrap.listen`. On the resulting scope, `findPortTransport` looks up a port by channel ID, while `findTransport` falls back to the local transport. Both roles share `PortDriver` and port ownership checks in `@typeport/duplex-transport-worker`. The Node `./process` entry point also requires `@typeport/duplex-transport-stream`.

**Rust drivers:** Choose the `duplex-client-driver-*` or `duplex-provider-driver-*` crate for the local role. Each pair shares its `duplex-transport-*` implementation. `duplex-tokio` supplies common runtime utilities and `duplex-provider-tokio` handles TCP accepts and worker dispatch. Call `Transport::prepare`, register endpoints through `PreparedTransport::transport`, then call `start` to enable input. Custom drivers install their input in `Driver::start`. The transport calls `Driver::handle_end` once at teardown. A panic in `submit` ends the transport before unwinding resumes; the record may already have reached the peer and is never retried.

**HTTP streaming:** Rust, TypeScript and .NET clients reopen a cleanly completed SSE or binary GET with the same transport ID only if that response advanced the receive cursor. Empty responses, heartbeats or duplicates alone end the stream at EOF, including when a proxy closes an idle stream. Long polling continues after an empty response. An interrupted POST is never replayed.

**Rust HTTP:** Providers can return a long poll or finish a streaming GET so the next request can acknowledge delivered batches while a POST waits for reads to resume.

**Rust WebSocket:** `WebSocketConnection::from_parts` adopts a WebSocket that another server, such as axum, accepted. It takes a stream and a sink of binary messages. Providers can call `ProviderConnection::adopt_parts` and clients `WebSocketConnector::adopt_parts` to prepare a transport from them directly.

**Clean EOF:** after the last complete record, call Rust `WeakTransport::handle_end_of_stream()`, the optional TypeScript `Receiver.handleEndOfStream()` or .NET `IDriverReceiver.PostEndOfStream()`. Local channels that already received a matching `Close` finish dispatching earlier complete notifications and replies on ordinary hub turns. In Rust, `Driver::handle_end` runs and `StreamDriver::disconnect_event()` completes once that dispatch finishes. In .NET, `PostEndOfStream()` returns whether the hub accepted the cleanup task.

**.NET drivers:** choose `Typeport.Duplex.Client.Driver.*` or `Typeport.Duplex.Provider.Driver.*` for HTTP, streams, WebSockets or workers. Each pair shares its `Typeport.Duplex.Transport.*` package. These packages replace `Typeport.Duplex.Driver.Stream`. Attach channels to `PreparedTransport.Transport`, then call `PreparedTransport.Start()` once. For TCP, use `ClientStreamDriver.ConnectAsync` and call `Prepare` on the returned `StreamDriver`, or accept connections with `TcpServer`, which replaces `TcpProvider`. `TcpServer` passes each `Transport` to a callback before it reads any input.

**.NET custom drivers:** `IDriver` declares its `Roles`, `Capabilities` and `WriteCompletion`. Pass the driver to `Transport.Prepare`. Install the receiver in `Start(IDriverReceiver)` and return a `Submission` from `Submit(record, sequence)`, which replaces `Send`. After `Submission.Pending`, call `IDriverReceiver.CompleteWrite(sequence)` once the write succeeds, or disconnect the receiver on failure. Drivers can also implement `IReadControl` to pause reads, `IWriteNotifications` to signal available capacity, `IRecordCapacity` to limit the next record and `IStreamWindow` to supply a default receive window when neither the protocol nor the channel specifies one.

**.NET targets:** The HTTP and WebSocket provider drivers, both worker drivers and `Typeport.Duplex.Transport.Worker` target `netstandard2.1` and `net10.0`. ASP.NET Core adapters and child processes require `net10.0`.

**.NET lifecycle:** A provider can disconnect a transport during setup. In ASP.NET Core, configure the full HTTP path including `PathBase`. Disposing a started HTTP driver directly reports `ConnectionLoss`. WebSocket writes preserve the first disconnect reason. Repeated endpoint capacity requests keep their original turn, and a reentrant write counts against the shared byte limit before the next admission.
