# duplex-tokio

## 1.0.0 · 2026-12-25

### Minor changes

- Relay ports apply backpressure in both directions. Rust callers must now await `sender.send(&batch)` on a mutable sender. TypeScript workers must upgrade both ends together to use port receipts. Stream readers can pause between records in the same read.

  **TypeScript 1.0:** obtain a `Relay` from `transport.relay(channelId, localRole, bundle?)` and use `relay.port` and `relay.close(reason)`. Pass the numeric channel ID and `Role.Client` or `Role.Provider`. Relay construction and write receipts are internal. Use `channel.state` or `subscribeAck` to observe activation. The channel handles connection IDs and activation; `ConnectionInit.generateConnectionId` and `ConnectionActive.connect` have been removed.

  Use channel sends and `context.respondWith` for output, `sendPrompt` for prompt delivery and `transport.drain()` to wait for writes. `Transport` no longer exposes endpoint attachment, security matching, raw `begin`/`commit`/`release`, flush and capacity controls, reservations, fragment marks or scheduling. The `Hub` and `Work` exports have been removed.

  Import `RouteContext`, `IncomingStream`, `ResponseStream`, `StreamWriter` and `ResponseWriter` with `import type`. Get these handles from the channel or router. `ConnectionInit`, `ConnectionActive`, `ConnectionFailure` and `ConnectionEnd` are now interfaces. Replace `instanceof` checks with a test of `state.kind`, for example `state.kind === ConnectionStateKind.Active` before reading `state.version`. State construction, session codecs and transition methods are internal.

  **TypeScript workers:** binding a second `PortDriver` to a busy port now throws, even immediately after channel closure. Reuse the same `Transport` to reopen a channel. Only an idle, unsecured transport can hand off its port. Close its channels, resume any paused reads and await `transport.drain()` first. Pending writes require a peer to acknowledge them.

  Relays and `drain` require a driver that tracks write completion. With an untracked driver, ordinary channels work, but TypeScript `relay` throws a `TypeError`, TypeScript `drain` rejects with a `TypeError`, and Rust `drain` returns an `UnhandledMessage` rejection. In a Rust bridge, keep the `ReceivedBatch` returned by `receive_pending()` until the destination flushes, then call `batch.acknowledge()`. Dropping the batch without acknowledging it closes that direction. A graceful close preserves previously admitted batches and dispatches earlier complete notifications before the close event.

  In Rust, `Relay::try_spawn_channel` returns a `RelayError` for a disconnected transport, untracked driver or duplicate endpoint before it passes a port to `spawn`. TypeScript `relay` throws on disconnected transports and `drain(signal)` supports cancellation. Rust test drivers can defer completion independently of the reported byte count.

  Value responses, stream completions and failures wait for transport capacity. Rust stream completion and failure values must now be `'static`. Use Rust `respond_with` or TypeScript `context.respondWith` to wait before constructing a large result.

  Requests and notifications share the incoming message limit. When both reads and writes are blocked, Duplex can reject unstarted requests with `Overload` to resume reading. A notification or deferred rejection exceeding the limit closes the affected channel with `Overload`.

  Rust and TypeScript providers activate only after committing the Ack and ignore repeats of an unanswered Open ID. A session ending during a write cannot consume the next session's messages. A request accepts responses from the moment its frame commits, including replies delivered synchronously by the driver.

  Rust and TypeScript discard an uncommitted stream segment if the exchange ends while an iterator or codec runs. The writer reports the error even when a new exchange reuses the same ID.

  Rust and TypeScript stop sending credit and cancellation frames for a request that ends during a capacity check. If cancellation arrives during the initial credit grant, the provider skips the handler.

  Relays check capacity for a complete batch before forwarding any slice. A relay waiting on manually flushed strategy data leaves room for sibling channels to write.

  TypeScript preserves the violation when a handler throws `ChannelError.createInvalid`. Rust and TypeScript report `HandlerFailure` when a rejection omits the violation required by `Invalid`, so the peer can settle the request.

### Patch changes

- typeport-cli, duplex-cs, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Security.Sources, Typeport.Duplex.Security, Typeport.Typecast.Binary.Sources, Typeport.Typecast.Binary: Generated C# providers apply the protocol's health check overrides through `HealthCheck.ApplyOverrides`. The Duplex and Typecast source packages can compile in a project that imports `System.IO` through implicit usings.

  Providers wait for the Ack to commit before activating a session. A close during notification delivery no longer permits queued messages to cross into a replacement session. If the provider cannot report a rejection within the frame limit or would need more than 16,384 deferred rejections, it closes the affected channel with `Overload` so callers can finish.

  A custom codec that rejects a request as `Invalid` without a violation now produces a decodable `HandlerFailure` rejection.
- duplex-core, duplex-strategy, duplex-strategy-batch, duplex-strategy-snapshot, typecast-binary, @typeport/duplex-core, @typeport/duplex-strategy, @typeport/duplex-strategy-batch, @typeport/duplex-strategy-snapshot, @typeport/typecast-binary, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Strategy.Sources, Typeport.Duplex.Strategy, Typeport.Duplex.Strategy.Batch.Sources, Typeport.Duplex.Strategy.Batch, Typeport.Duplex.Strategy.Snapshot.Sources, Typeport.Duplex.Strategy.Snapshot, Typeport.Typecast.Binary: Duplex channels can request a prompt flush or publish keyed snapshots of explicitly selected notifications. Pending snapshots share the transport byte budget and have per-type limits and expiry. Ordinary sends retain ordered batching. The wire format is unchanged.

  In Rust, `duplex-transport` includes the strategy contracts and ordered planner as dependencies; in TypeScript and .NET, core includes them. Applications can register independent delivery strategies on the same transport and bind each declared notification to one strategy. The optional snapshot package manages key replacement, expiry, scheduling and statistics. The binary writers support size-limited encoding for delivery candidates.
- duplex-client-driver-http, duplex-client-driver-stream, duplex-client-driver-websocket, duplex-client-driver-worker, duplex-core, duplex-provider-driver-http, duplex-provider-driver-stream, duplex-provider-driver-websocket, duplex-provider-driver-worker, duplex-provider-tokio, duplex-transport, duplex-transport-http, duplex-transport-stream, duplex-transport-websocket, duplex-transport-worker, @typeport/duplex-core, @typeport/duplex-driver-http, @typeport/duplex-driver-stream, @typeport/duplex-driver-websocket, @typeport/duplex-driver-worker, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream.Sources, Typeport.Duplex.Driver.Stream: **Custom drivers in Rust and TypeScript:** implement `submit(batch, sequence)` and return a `Submission`. Rust drivers declare `const COMPLETION: CompletionMode`; TypeScript drivers set `writeCompletion` (default `WriteCompletion.Untracked`). Tracked drivers return `Submission::Complete` in Rust or `Submission.COMPLETE` in TypeScript for synchronous success. After returning a pending result, report success exactly once with `WeakTransport::complete_write(sequence)` or `Receiver.completeWrite(sequence)`, or end the transport on failure. Transports ignore stale sequences and close on premature completion.

  **Failure reporting:** `FailureCategory` distinguishes read, write, flush, framing and security failures. Only failed writes count toward submission failures. Exclude refusals, peer disconnects and failed flushes. Tracked Rust drivers that report failed writes with `WeakTransport::fail_write(sequence, FailureCategory::Write)` can enable `Driver::REPORTS_WRITE_FAILURES`. In .NET, implement `IFailureReports` if the driver reports every failed write by throwing from `IDriver.Send` or by calling `Transport.Disconnect(FailureCategory.Write)`.

  **TypeScript write failures:** return `Submission.fail(reason, 'write')` for a synchronous write failure. If a write fails after `Submission.PENDING`, call `receiver.handleDisconnect(reason, 'write')`. Return `Submission.fail(reason)` for a refusal. Set `reportsSubmissionFailures` to `true` if the driver reports every write failure. With this opt-in, core also counts exceptions thrown directly by `submit` as write failures. Otherwise `submissionFailures` is `undefined` in metrics.

  **TypeScript drivers and scheduling:** pass a custom `Scheduler` to `new Transport(driver, { scheduler })` or use the default `RuntimeScheduler`. The HTTP, stream, WebSocket and worker drivers declare `@typeport/duplex-core` as a peer dependency. HTTP separates connection posting from downstream event parsing. WebSocket signals write readiness on open and preserves failure reasons.

  **TypeScript workers:** import `PortDriver` from `@typeport/duplex-driver-worker`. It accepts a `MessageTarget` and replaces `MessageTargetDriver`. Pass a `ChannelFactoryTable` to `WorkerHost` to create the host's channels. In the worker, use `WorkerScope.accept` or `WorkerScope.listen` to receive transferred ports. Look up a transport with `findPortTransport` or `findTransport` using a `ChannelDescriptor` (a numeric ID or an object with `channelId`). Only `findTransport` falls back to the local transport. Workers validate incoming port payloads before changing forwarding state.

  **Rust drivers:** Choose the `duplex-client-driver-*` or `duplex-provider-driver-*` crate for the local role. Each pair shares its `duplex-transport-*` implementation. `duplex-tokio` supplies common runtime utilities and `duplex-provider-tokio` handles TCP accepts and worker dispatch. Call `Transport::prepare`, register endpoints through `PreparedTransport::transport`, then call `start` to enable input. Custom drivers install their input in `Driver::start`. The transport calls `Driver::handle_end` once at teardown. A panic in `submit` ends the transport before unwinding resumes; the record may already have reached the peer and is never retried.

  **Clean EOF:** after the last complete record, call Rust `WeakTransport::handle_end_of_stream()`, the optional TypeScript `Receiver.handleEndOfStream()` or .NET `Transport.PostEndOfStream()`. Local channels that already received a matching `Close` finish dispatching earlier complete notifications and replies on ordinary hub turns. In Rust, `Driver::handle_end` runs and `StreamDriver::disconnect_event()` completes once that dispatch finishes. In .NET, `PostEndOfStream()` returns whether the hub accepted the cleanup task.

  **.NET stream driver:** replace `TcpProvider` with `TcpServer`. The application owns accepted `StreamDriver` instances and can also create a driver with `StreamDriver.CreateFromTcpClient`. The driver limits the records and bytes awaiting the hub. `IReadControl` lets the transport pause reads independently of those limits. `IWriteNotifications` lets the driver signal available capacity as outbound queues drain. Custom drivers can implement `IStreamWindow` to supply a default receive window when neither the protocol nor the channel specifies one.
- duplex-channel, duplex-core, duplex-event-log, duplex-metrics-channel, duplex-metrics-transport, duplex-transport, @typeport/duplex-core, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream.Sources, Typeport.Duplex.Driver.Stream: Add independent opt-in metrics and bounded event logging for transports and channels across Rust, TypeScript, and .NET, both disabled by default.

  Rust applications can select `duplex-metrics-transport`, `duplex-metrics-channel`, and `duplex-event-log` independently. TypeScript exposes `MetricsReader`, `ChannelMetricsReader`, and `LogReader`, and .NET exposes matching monitoring readers and options on `Transport`, `DuplexChannel`, and `StreamDriver`. The transport owner records the final counts and events at shutdown. Exporters can read them without delaying protocol traffic.
- typeport-cli, duplex-channel, duplex-client, duplex-core, duplex-cs, duplex-local-messaging, duplex-provider, duplex-relay, duplex-rs, duplex-test-support, duplex-transport, duplex-ts, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary-layout-ts, typecast-binary-ts, typecast-json-ts, typecast-ts, typedef-cs, typedef-ts, @typeport/duplex-client, @typeport/duplex-core, @typeport/duplex-provider, Typeport.Tools, Typeport.Duplex.Client.Sources, Typeport.Duplex.Client, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Provider.Sources, Typeport.Duplex.Provider: Split client and provider role implementations out of Duplex core into dedicated packages across Rust (`duplex-client`, `duplex-provider`), TypeScript (`@typeport/duplex-client`, `@typeport/duplex-provider`), and .NET (`Typeport.Duplex.Client`, `Typeport.Duplex.Provider`, and their `.Sources` packages). Both roles share the same core channel, exchange engine, transport, and delivery policies without changing the wire format.

  **Rust:** `duplex-core` defines protocol descriptors and wire values. `duplex-transport` owns framing, scheduling and output, while `duplex-channel` manages sessions, handlers and exchanges. Call `connect` or `open` on `duplex_client::Client` to obtain a `ClientChannel`, or `listen` on `duplex_provider::Provider` to obtain a `ProviderChannel`. Before listening, register provider migrations with `migrate` and declared handshake handlers with `handle_connect`. Generated bindings serve the role that the target's `role` key or `--role` selects, and check `GENERATED_CODE_1_0` on `duplex-core`, `duplex-transport`, `duplex-channel` and the crate of that role. Only provider bindings include migration adapters. If a crate renames or re-exports a runtime crate, set its path with the `core`, `transport`, `channel`, `client` or `provider` option.

  **TypeScript:** `@typeport/duplex-core` exposes the `@typeport/duplex-core/role` subpath contract. `@typeport/duplex-client` exports `ClientChannel` and `@typeport/duplex-provider` exports `ProviderChannel`, `OpenHandler`, and `Migration`, both declaring `@typeport/duplex-core` as a peer dependency. `duplex-ts`, `typeport-generator-ts`, and `typedef-ts` emit role-specific imports, alias imported bases when protocol peer names collide, omit provider migrations for client targets, and check `GENERATED_CODE_1_0` on core and the role package.

  Generated TypeScript schemas, binary and JSON codecs, and protocols use private import names and qualify shadowed globals. Major-version adapters refer to each version's declared protocol name.

  **.NET:** `Typeport.Duplex.Client` and `Typeport.Duplex.Provider` share `DuplexChannel` and the exchange engine in `Typeport.Duplex.Core`. Both roles support typed unary calls, declared failures (`CallResult<T, TFailure>`), downloads (`IDownload`), uploads (`IUpload`), bidirectional streams (`IDuplexCall`), reverse requests, per-exchange deadlines, cancellation, `RespondWith`, custom `IPayloadCodec` implementations, and budgeted manual `Hub` execution. Providers can handle declared handshakes asynchronously with `HandleOpen`.

  The binary role packages pin the exact matching `Typeport.Duplex.Core` version. Their `.Sources` counterparts pin `Typeport.Duplex.Core.Sources` the same way. Both forms include a transitive MSBuild check (`TPD001`) that fails compilation on version mismatches. `duplex-cs`, `typeport-generator-cs`, `typedef-cs`, and `Typeport.Tools` generate both `client` and `provider` roles under `.Client` and `.Provider` namespaces, validate direct imports and C# name collisions (`CsNameTable`), detect duplicate MSBuild output paths, and emit `GeneratedCode_1_0Attribute` together with `GeneratedClientCode_1_0Attribute` or `GeneratedProviderCode_1_0Attribute`.

  Regenerate Duplex bindings for all three runtimes. Core no longer supplies the 0.1 or 0.6 Duplex contract markers. In Rust, `duplex-local-messaging` supplies paired ports with explicit batch acknowledgments. Pass a transport and the local channel ID and role to `duplex_relay::Relay::spawn_channel` or `try_spawn_channel`. When the destination has no capacity, the relay pauses the source where supported.

  All three runtimes check transport security and signing requirements before making an endpoint routable so incompatible endpoints remain inert until their scheduled local `Insecure` close.
- typeport-cli, duplex-core, duplex-cs, duplex-protocol, duplex-rs, duplex-ts, @typeport/duplex-core, Typeport.Duplex.Core: Declare `snapshot by entity_id` on a notification to enable replacement of pending updates by a required `u32` field. Rust, TypeScript and C# bindings read the key from the message and require the Duplex 1.0 runtime contract. Changing an existing message's snapshot declaration requires a new protocol major. Ordinary sends remain ordered.

  Regenerate snapshot bindings with the 1.0 generator. Rust and TypeScript check `GENERATED_CODE_1_0` on both core and the selected role; Rust also checks `duplex-transport` and `duplex-channel`. C# checks `GeneratedCode_1_0Attribute` and either `GeneratedClientCode_1_0Attribute` or `GeneratedProviderCode_1_0Attribute`.
- duplex-client-strategy, duplex-client-strategy-batch, duplex-client-strategy-snapshot, duplex-core, duplex-provider-strategy, duplex-provider-strategy-batch, duplex-provider-strategy-snapshot, duplex-strategy, duplex-strategy-batch, duplex-strategy-snapshot, @typeport/duplex-core, @typeport/duplex-strategy, @typeport/duplex-strategy-batch, @typeport/duplex-strategy-snapshot, Typeport.Duplex.Core.Sources, Typeport.Duplex.Core, Typeport.Duplex.Strategy.Sources, Typeport.Duplex.Strategy, Typeport.Duplex.Strategy.Batch.Sources, Typeport.Duplex.Strategy.Batch, Typeport.Duplex.Strategy.Snapshot.Sources, Typeport.Duplex.Strategy.Snapshot: Separate ordered batch planning and optional delivery policy contracts into distinct modules across the Rust, TypeScript, and .NET strategy packages (`duplex-strategy`, `duplex-strategy-batch`, `duplex-strategy-snapshot`), with direct unit tests covering bundles, fragment ranges, share rotation, snapshot admission, limits, selection, and expiry.

  Rust clients and providers each use their own typed sender and batch policy. To offer keyed snapshots, import `SnapshotExt` from `duplex-client-strategy-snapshot` or `duplex-provider-strategy-snapshot` for the sending role.

  At the exact expiry boundary, the transport advances due work before offering a key. An already processed deadline cannot repeatedly schedule immediate callbacks or hide another strategy's future deadline. After a successful partial selection, the transport reconsiders an unchanged overdue deadline if that strategy still has frames to send. Drivers that guarantee capacity notifications no longer need fallback polling.
- @typeport/duplex-core, @typeport/duplex-security: Extract Noise transport encryption, Ed25519 identities, and signed batches from `@typeport/duplex-core` into `@typeport/duplex-security` (`Security`, `SecurityRole`, `SecurityOptions`, and `EntropyUnavailable`). Plain `@typeport/duplex-core` builds no longer depend on `@noble/*` packages.

  `@typeport/duplex-core` retains the record-security contract (`RecordSecurity`, `SecurityFactory`, `ReceiveOutcome`, and `ReceiveOutcomeKind`) and enforces required security levels and batch signing without falling back to plaintext. `@typeport/duplex-security` declares `@typeport/duplex-core` as a peer dependency.
- typecast-binary, typecast-binary-layout-rs, typecast-binary-rs, typecast-core, typecast-stream, @typeport/typecast-stream, Typeport.Typecast.Stream.Sources, Typeport.Typecast.Stream: **Rust binary append encoding:** Add scoped append encoding (`Append`, `BinaryOutput`, `Encode::encode_append`, and `BinaryWriter::append` / `start_append`) in `typecast-core` and `typecast-binary`, and update `typecast-binary-rs` and `typecast-binary-layout-rs` so generated Rust binary codecs write directly into output buffers without per-item intermediate writers. Generated Rust binary modules now reference `GENERATED_CODE_1_0` on `typecast-core` and `typecast-binary`, while both crates retain their `0.1` and `0.6` markers for earlier generated modules.

  **Record boundaries:** Rust `RecordStream::unread_bytes()` and TypeScript `RecordStream.isEmpty` let stream drivers distinguish clean EOF from a truncated record.

  **TypeScript and .NET stream memory bounds:** `ChunkAssembler` in `@typeport/typecast-stream` and `Typeport.Typecast.Stream` (and `.Sources`) now grows its buffer geometrically in proportion to received bytes instead of allocating the announced record limit on the first chunk. .NET `ChunkAssembler` adds an `Add` overload that copies a chunk from a `ReadOnlySpan<byte>`. .NET `RecordStream` adds `IRecordQuota`-gated `Process`, exposes `UnreadBytes`, and reclaims excess read buffers above 256 KiB once unread bytes fit in the initial buffer.
- duplex-client-driver-websocket, duplex-provider-driver-websocket, duplex-transport-websocket: `WebSocketConnection::from_parts` adopts a WebSocket that another server, such as axum, accepted. It takes a stream and a sink of binary messages. Providers can call `ProviderConnection::adopt_parts` and clients `WebSocketConnector::adopt_parts` to prepare a transport from them directly.

## 0.6.1 · 2026-12-23

### Patch changes

- reman-typeport, reman-es-typeport: The `reman-typeport` worker uses reman 1.3 and typeport 0.6. It keeps working with reman 1.2.

## 0.6.0 · 2026-12-23

### Patch changes

- typeport-generator-rs, typecast-binary, typecast-core, @typeport/duplex-core, @typeport/typecast-binary: Rust binary writers use `Encode::encode_items` to write lists of bytes, booleans and floating-point values in bulk. The default method encodes each item in order. Rust generation formats modules without cloning their syntax trees.

  TypeScript Duplex writes the last slice directly into an independently owned batch using `BinaryWriter.fromPrefix`. Outgoing requests allocate a delivery queue only when stream items need to wait.
- typecast-binary-layout-rs, typecast-core, typecast-json, typecast-json-rs, typecast-module-rs, typecast-stream, typecast-termbase-rs, typedef-core, typedef-rs, @typeport/typecast-binary, @typeport/typecast-core, @typeport/typecast-json, Typeport.Typecast.Json: JSON writers check enum record keys at the same minor as enum values. Regenerate Rust modules to pick up the key metadata and the fixes for fields that shadow decoder variables and enum members named `Err`. Rust's default JSON writer uses the newest minor.

  TypeScript preserves a leading U+FEFF in binary strings, avoids unnecessary UTF-8 copies, rejects out-of-range JSON floats and unpaired surrogates, and requires mandatory fields to be present on the decoded object. `ImportMinorMapping.resolve` now also accepts a mapping directly as a static method. Large newline-delimited records no longer grow byte by byte in Rust, and .NET handles the maximum configured length without overflow.
- Typeport.Duplex.Driver.Stream, Typeport.Typecast.Binary: `LengthEnvelope.WriteHeader` appends a length prefix to an existing binary writer. The Duplex stream driver reuses that writer across direct and queued writes, avoiding per-record header allocations.
- duplex-cs, Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream, Typeport.Duplex.Security.Sources, Typeport.Duplex.Security: `Typeport.Duplex.Security` encrypts .NET transports with the same Noise handshake as Rust and TypeScript, with optional identities and signed batches. `Transport`, `StreamDriver` and `TcpProvider` take it as `security`. Protocols that declare `security` now connect on .NET once their provider is regenerated; their generated code requires `Typeport.Duplex.GeneratedCode_0_6`.
- Typeport.Duplex.Core, Typeport.Duplex.Driver.Stream: A .NET TCP client that stops reading no longer blocks the other connections of its hub. `StreamDriver` writes a batch of up to 2 KiB immediately when the socket polls as writable, and queues other batches for a writer thread per connection. Batches of up to 16 KiB share one write with their length header. `StreamDriver.Dispose` writes the batches already sent before it closes the stream, for at most 5 seconds.

  Channels fail new writes as `Overload` once 16 MiB await transmission, including the bytes a driver reports through the new `IQueuingDriver.QueuedBytes`. An `Overload` thrown by a send inside a router's method drops that message instead of ending the hub's thread.
- duplex-core, @typeport/duplex-core, Typeport.Duplex.Core: An incomplete notification no longer causes a scan of all waiting work for every new message. Fragments from other connections and repeated handshakes no longer interfere with reassembly. Oversized duplicate requests cannot reject the original pending request.

  In Rust and TypeScript, oversized final responses now release the pending request slot. TypeScript also drains deferred stream credit without repeatedly scanning removed grants.

  TypeScript and .NET discard queued notifications from an earlier session even when the connection id is reused. In .NET, an old request can no longer consume a new session's pending exchange id.
- duplex-core, @typeport/duplex-core: Secure transports encrypt with native code: Node uses `node:crypto` for ciphers, keys and signatures, and Rust uses `ring` for ChaCha20-Poly1305. Browsers and WebAssembly keep the previous implementations. The encrypted format is unchanged, so old and new peers connect. Building the Rust `security` feature now needs a C compiler, except for WebAssembly.
- duplex-core, @typeport/duplex-core, Typeport.Duplex.Core: Messages queued before a connection are no longer lost when 16 MiB already await transmission. A provider responds to an `Open` once its `Ack` can be written; before, it became active although the client never received the `Ack`. Queued messages stay in order until they can be written. Once connected, new messages fail as `Overload` until then.

  Stream credit, cancellations and rejections are no longer lost at this limit; they are written once there is capacity. Deferred credit is discarded with its stream. Before, a stream could stall, a canceled request could keep running, and a rejected request could remain without a response.

  In TypeScript, health checks, `close`, cancellations and reads from a stream no longer throw `Overload`.

  TypeScript no longer grants credit for items read after the end of their stream.
- duplex-core, duplex-rs, typecast-binary, typecast-binary-layout-rs, typecast-stream: Rust Duplex channels can borrow incoming request data with `handle_ref`. Register it before other handlers for that request and call `into_owned()` to retain or forward the request. Bindings with borrowed requests require the 0.6 Duplex runtime contract. Existing bindings and owned handlers continue to work. Binary readers use SIMD UTF-8 validation on supported targets, and fragmented records reserve space for the tail once at least half the record has arrived.
- duplex-core, @typeport/duplex-core, @typeport/duplex-driver-stream, @typeport/typecast-stream, Typeport.Duplex.Core: Rust and TypeScript Duplex check the 1 ms processing budget between handlers. Rust also transfers pending work to another scheduler if the connection due to run it is dropped.

  The .NET hub handles at most 1024 messages or 1 ms of messages per task, and alternates between its transports. Before, a transport handled every message of a batch before another transport could run. `Transport.Receive` can now return before all messages of its batch are handled; the remaining ones run as hub tasks, or are dropped if the transport disconnects first, as in Rust and TypeScript.

  The .NET hub alternates between tasks and due timers. Before, timers such as health checks waited until no task was left, which sustained traffic could delay indefinitely. An interval that is overdue by several periods now runs once instead of once per period.

  The Node stream driver can reuse storage for split batches of fragments. TypeScript receivers opt in with `receiveReusable`, and `RecordStream.process` accepts an optional callback for assembled records. Returning `true` releases the array for reuse.

  The TypeScript frame encoder calls the negotiated payload codec directly, avoiding a callback allocation for each message and stream item.
- duplex-core, @typeport/duplex-core, @typeport/duplex-driver-stream, @typeport/typecast-binary, @typeport/typecast-core, @typeport/typecast-stream: Small writes queued behind a large Duplex request no longer flush a fragment on every write. Rust and TypeScript preserve channel order and count all pending bytes toward the transport limit. The Node stream driver groups large socket batches with their length headers without copying the payload. TypeScript length-prefixed envelopes can expose `readRecordHeader` so the stream reader can assemble split records directly in the receiving array.
- @typeport/duplex-core, @typeport/duplex-driver-stream: The Node stream driver groups stream items, credit updates and response endings written by promise continuations in the same turn. Short batches use one buffer for the length and payload. The wire format and credit rules are unchanged.

  Custom TypeScript drivers can opt into this scheduling with `deferStreamFlush`. Existing drivers keep their current flush behavior.
- duplex-core, typecast-stream, @typeport/duplex-core: Duplex updates adaptive stream windows only when the largest observed item grows and stops replenishing credit when draining completed responses. Rust routes reassembled requests without copying the complete frame and avoids doubling the assembly buffer for a short final chunk.

  TypeScript `sendAll` finishes when the last item uses the remaining credit and excludes waits for response credit from the handler timeout. Channels sharing a batch now use integer fragment sizes in bytes even when the batch length is not evenly divisible among them.

  On Node.js, Duplex uses `Buffer.concat` for large contiguous payloads in the final slice. Drivers still receive an independently transferable `Uint8Array` for each batch.
- duplex-rs, typeport-generator-rs, typecast-binary-layout-rs, typecast-json-rs, typecast-termbase-rs, typedef-rs: Generated Rust passes `cargo clippy -- -D warnings -W clippy::pedantic` without allowances in the crate that includes it. Long numbers have digit separators (`4_294_967_295`, `100_000.25`), impls elide lifetimes they name once, conversions to owned values name `into_owned` instead of a closure, defaults name their type, match branches with the same value are joined, a `bool` map with one value for both is that value, and a field read with a single key or a `bool` source is an `if`. What a schema itself states gets a narrow `#[allow(..., reason = ...)]` on the generated item: a float bound close to a constant such as `f32(-1.5708..=1.5708)` (`clippy::approx_constant`, which denies by default), enum variants named after their enum or sharing a word, structs of more than three `bool` fields, fields named after their struct, optional fields that may be null (`Option<Option<T>>`) and functions with one part per schema item. Generated send and migration methods document their errors. The generated `attach_dispatch` takes the dispatch as `&Rc<T>` instead of `Rc<T>`: callers pass `&Rc::new(dispatch)`.
- typeport-cli, typedef-commands, typedef-schema, typedef-schema-history, reman-typeport, reman-es-typeport: `typeport generate` reports conflicting outputs before writing. `typeport lock` validates the requested definitions and their open dependencies before locking, and `typeport check` verifies generated notes. The Reman worker reads versions and lock state from `.history/*.data` and recognizes imports across whitespace and comments.
- @typeport/typecast-core, @typeport/typecast-json, @typeport/typecast-stream, Typeport.Typecast.Core, Typeport.Typecast.Json, Typeport.Typecast.Stream: TypeScript and .NET stream readers resume newline searches at the first unread chunk of an incomplete JSON record. Custom envelopes can opt in through `resumeRecord` or `IResumableEnvelope`.
- typecast-json, @typeport/typecast-json, Typeport.Typecast.Json: JSON codecs format and read values with less work, and write the same text. TypeScript uses Node's `Buffer` for base64 where it exists, checks strings with `String.prototype.isWellFormed`, and tries at most three more precisions for a 32-bit float that needs more than six digits. Rust formats 32-bit floats directly, reads integers in one pass, and searches escaped strings with `memchr`. .NET copies strings that require no escaping directly, and escapes others without a `StringBuilder`.
- duplex-core, duplex-driver-stream, duplex-driver-websocket, @typeport/duplex-core, @typeport/duplex-driver-http, @typeport/duplex-driver-stream, @typeport/duplex-driver-websocket: The 16 MiB limit on bytes awaiting transmission now counts the batches a driver has queued but not yet written, through the new `Driver::queued_bytes` (Rust) and `Driver.getQueuedBytes` (TypeScript), which default to 0. The stream drivers report their unwritten bytes, so new writes over a stream whose peer stopped reading fail as `Overload` instead of queueing without limit. A stream driver whose write fails drops its queue and reports no queued bytes.

  WebSocket drivers count outstanding bytes through flush in Rust and while connecting or buffered by the browser in TypeScript. The TypeScript HTTP driver counts queued and in-flight POST bodies, splits requests between complete batches at `maxPostBytes` (16 MiB by default), and creates a queue on reconnect. A single framed batch larger than the configured maximum disconnects the transport.

  When only one channel is sending, both transports can send keyed bundles in order without grouping channels by bundle.
- typeport-generator-rs, typecast-binary, typecast-core, typedef-schema: Rust binary readers decode fixed-width primitive lists in bulk. `Decode` and `BorrowDecode` provide default methods for consecutive items so existing codecs keep their scalar behavior.

  Schema history replay and version comparison index item paths and declaration names. The Rust generator avoids cloning function bodies when checking their formatted length.
- typeport-cli, duplex-core, duplex-cs, duplex-protocol, duplex-rs, duplex-ts, typeport-generator-cs, typeport-generator-rs, typeport-generator-ts, typecast-binary, typecast-binary-cs, typecast-binary-layout, typecast-binary-layout-cs, typecast-binary-layout-rs, typecast-binary-layout-ts, typecast-binary-rs, typecast-binary-ts, typecast-core, typecast-json-cs, typecast-json-ts, typecast-rs, typecast-termbase-cs, typecast-termbase-greyscript, typecast-termbase-layout, typedef-cs, typedef-rs, typedef-schema, typedef-schema-definition, typedef-schema-history, typedef-ts, @typeport/typecast-binary, Typeport.Typecast.Binary: Select `string<utf16le>` for UTF-16LE binary fields and Duplex payloads. `string` and `string<utf8>` retain the existing UTF-8 layout and fingerprints. Switching encodings requires a new schema or protocol major. String constraints still count UTF-8 bytes. Rust generator extensions matching `TypeRef::String` or `TypeShape::String` now receive the encoding before the requirements.

## 0.5.1 · 2026-12-16

### Patch changes

- typecast-json-ts, @typeport/typecast-json: Generate valid TypeScript JSON encoders for empty structs, including inherited empty structs.

## 0.5.0 · 2026-12-15

### Patch changes

- duplex-driver-process: `Command::spawn_plain` and `PlainProcess` are removed; start programs as workers with `Command::spawn`.
- typeport-generator-rs, typecast-binary-layout-rs, typedef-rs: The Rust generator no longer fails on a protocol or schema that imports a schema under an alias (`use releases as setup;`) and uses one of its unions or structs with text or lists, such as `union ReleaseTag { Latest, Exact { name: string } }`, in a field, an optional field or a list. It failed with "`Setup.ReleaseTagRef` is not a valid Ident"; the borrowed `ReleaseTagRef` type now has the path of the imported schema's module.

## 0.4.0 · 2026-12-14

### Patch changes

- duplex-driver-process: The host starts plain processes, processes without a duplex transport: `Command::spawn_plain` returns a `PlainProcess` whose standard output lines go to a callback, with standard input null and the same environment, standard error, tree kill, exit and kill on drop as a worker. `Command::hide_window(true)` starts a program without a console window on Windows (`CREATE_NO_WINDOW`); other systems open none. `ProcessThread::start` runs a worker the host started itself, through `Process::from_parts`, on a thread of its own.

## 0.3.0 · 2026-12-14

### Patch changes

- Dropping a `CallStream`, or the future of `LocalCaller::call`, now always drops the job without running it again. Before, a job that was woken at the same moment could run once more.
- @typeport/cli: `@typeport/cli` has eight optional `@typeport/cli-<platform>` dependencies at its own version. The package manager installs the one for the current platform, and all eight are released with `@typeport/cli`.
- typeport-cli: Each typeport release publishes the `reman-typeport` worker for schema and protocol folders on all eight platforms, the `reman-catalog.json` catalog for reman 1.1, and `SHA256SUMS` with the checksum of every release asset. The release no longer includes `reman-typeport-worker` or its `reman-plugin.json` manifest.
- reman-typeport: The `schema` and `duplex` ecosystems use the `reman-typeport` worker with reman 1.1. A repository configures `typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"` in `[catalogs]` instead of `[plugins.typeport]`. reman runs the lock command without a shell and passes each folder in `{folders}` as a separate argument.

## 0.2.0 · 2026-12-13

`LocalThread` runs a named thread with a current-thread runtime and a `LocalSet`, whose task owns `!Send` state built
on it, such as a transport and its channels. `LocalCaller`, from `LocalThread::caller` or `LocalCaller::serve` on an
existing `LocalSet`, runs closures on that task from any thread: `call` awaits the output, `call_sync` blocks for it
(and returns `CallError::WouldBlock` on a thread that runs a Tokio runtime), and `call_stream` returns a `CallStream`
of the items the job sends through its `CallWriter`, then its output. The stream's buffer is bounded, so a job waits
while its caller doesn't read, and dropping the stream or the future of `call` drops the job's future.

`ThreadSetup::spawn` starts a named thread that sets up its state before it runs, and returns once the thread
reported its setup through the `ThreadSetup` it gets (`succeed` or `fail`), or with an error that names the thread
when the setup panicked. `LocalThread` and `duplex-driver-process`'s `HandlerThread` start with it.

## 0.1.0 · 2026-12-12

First release.
