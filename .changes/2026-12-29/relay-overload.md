---
rs/duplex-core: major
rs/duplex-driver-memory: minor
rs/duplex-driver-process: patch
rs/duplex-driver-stream: minor
rs/duplex-driver-web: minor
rs/duplex-test-support: minor
rs/duplex-tokio: minor
rs/typecast-stream: minor
ts/@typeport/duplex-core: major
ts/@typeport/duplex-driver-stream: minor
ts/@typeport/duplex-driver-worker: major
ts/@typeport/typecast-stream: minor
---

Relay ports apply backpressure in both directions. Rust callers must now await `sender.send(&batch)` on a mutable sender. TypeScript workers must upgrade both ends together to use port receipts. Stream readers can pause between records in the same read.

**TypeScript 1.0:** obtain a `Relay` from `transport.relay(channelId, localRole, bundle?)` and use `relay.port` and `relay.close(reason)`. Pass the numeric channel ID and `Role.Client` or `Role.Provider`. Relay construction and write receipts are internal. Use `channel.state` or `subscribeAck` to observe activation. The channel handles connection IDs and activation; `ConnectionInit.generateConnectionId` and `ConnectionActive.connect` have been removed.

Use channel sends and `context.respondWith` for output, `sendPrompt` for prompt delivery and `transport.drain()` to wait for writes. `Transport` no longer exposes endpoint attachment, security matching, raw `begin`/`commit`/`release`, flush and capacity controls, reservations, fragment marks or scheduling. The `Hub` and `Work` exports have been removed.

Import `RouteContext`, `IncomingStream`, `ResponseStream`, `StreamWriter` and `ResponseWriter` with `import type`. Get these handles from the channel or router. `ConnectionInit`, `ConnectionActive`, `ConnectionFailure` and `ConnectionEnd` are now interfaces. Replace `instanceof` checks with a test of `state.kind`, for example `state.kind === ConnectionStateKind.Active` before reading `state.version`. State construction, session codecs and transition methods are internal.

**TypeScript workers:** binding a second `PortDriver` to a busy port now throws, even immediately after channel closure. Reuse the same `Transport` to reopen a channel. Only an idle, unsecured transport can hand off its port. Close its channels, resume any paused reads and await `transport.drain()` first. Pending writes require a peer to acknowledge them.

Relays and `drain` require a driver that tracks write completion. With an untracked driver, ordinary channels work, but TypeScript `relay` throws a `TypeError`, TypeScript `drain` rejects with a `TypeError`, and Rust `drain` returns an `UnhandledMessage` rejection. In a Rust bridge, keep the `ReceivedBatch` returned by `receive_pending()` until the destination flushes, then call `batch.acknowledge()`. Dropping the batch without acknowledging it closes that direction. A graceful close preserves previously admitted batches and dispatches earlier complete notifications before the close event.

Rust `try_spawn_channel` reports a disconnected transport, untracked driver or duplicate endpoint before creating a port. TypeScript `relay` throws on disconnected transports and `drain(signal)` supports cancellation. Rust test drivers can defer completion independently of the reported byte count.

Value responses, stream completions and failures wait for transport capacity. Rust stream completion and failure values must now be `'static`. Use Rust `respond_with` or TypeScript `context.respondWith` to wait before constructing a large result.

Requests and notifications share the incoming message limit. When both reads and writes are blocked, Duplex can reject unstarted requests with `Overload` to resume reading. A notification or deferred rejection exceeding the limit closes the affected channel with `Overload`.

Rust and TypeScript providers activate only after committing the Ack and ignore repeats of an unanswered Open ID. A session ending during a write cannot consume the next session's messages. A request accepts responses from the moment its frame commits, including replies delivered synchronously by the driver.

Rust and TypeScript discard an uncommitted stream segment if the exchange ends while an iterator or codec runs. The writer reports the error even when a new exchange reuses the same ID.

Rust and TypeScript stop sending credit and cancellation frames for a request that ends during a capacity check. If cancellation arrives during the initial credit grant, the provider skips the handler.

Relays check capacity for a complete batch before forwarding any slice. A relay waiting on manually flushed strategy data leaves room for sibling channels to write.

TypeScript preserves the violation when a handler throws `ChannelError.createInvalid`. Rust and TypeScript report `HandlerFailure` when a rejection omits the violation required by `Invalid`, so the peer can settle the request.
