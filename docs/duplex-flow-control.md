# Duplex flow control and ownership

How the Rust, TypeScript and .NET runtimes admit, order and complete writes, and which object owns each decision. The
[Duplex specification](../libs/duplex/SPEC.md) defines observable behavior; this document explains the structure that
upholds it. [Earlier designs](#earlier-designs) lists the proposals it replaces.

## Rules

1. **One writer per transport.** Every channel, relay and delivery strategy on a transport shares one byte budget, one
   batch planner and one path to the driver.
2. **Pressure reaches the sender.** At the 16 MiB admission threshold an asynchronous writer waits and a synchronous
   send fails with `Overload`. A relay stops reading its source.
3. **No backlog of refused writes.** A refused application write stays with its caller. Duplex stores unsent work only in
   the places listed under [Bounded storage](#bounded-storage).
4. **Capacity, commit and completion are separate events.** A writable driver says nothing about an earlier record. A
   commit moves a frame into ordered output. A completion means that the driver finished one record locally. None of them
   confirms that the peer processed a message.

The threshold controls admission. A frame admitted just below it can exceed it, and decoded values and application
promises are not counted. It is not a limit on process memory.

## Module boundaries

```text
application / generated bindings
             |
     client or provider role
             |
          channel ------ exchanges        relay ------ port
             |                              |
             +--------------+---------------+
                            |
                        transport
                       /         \
            input, dispatch     writer ------ delivery strategies
                       \         /
                         driver

hub: divides runnable work between the transports of a thread
```

| Owner             | Decides                                                                                        | Never inspects                                |
| ----------------- | ---------------------------------------------------------------------------------------------- | --------------------------------------------- |
| Driver            | Physical reads and writes, queued bytes, hard record limits, local completion                  | Frames, channels, exchanges                   |
| Transport input   | Security, aliases, routing, dispatch order, fragment positions, read suspension                | Handler types, rejection codes                |
| Transport writer  | Byte accounting, turns, reservations, ordered output, submission                               | Exchange IDs, stream credit, application keys |
| Ordered planner   | Bundle order, channel shares and fragment ranges                                               | Message meaning, key replacement              |
| Delivery strategy | Replacement, eligibility, expiry and flush time of its own handles                             | Payloads, driver, protocol controls           |
| Channel           | Current attempt and session, preconnection messages, deferred protocol frames, overload policy | Driver queues, relay state                    |
| Exchange          | One request: deadline, cancellation, credit, pending result or builder                         | Sibling channels, driver state                |
| Relay             | One route, its aliases, one batch per direction, source end                                    | Typed payloads, response lifecycle            |
| Hub               | Which transport runs next, within 1,024 messages or 1 ms                                       | Which operation to reject or encode           |

### Core layout

All three runtimes separate Client and Provider. Both roles share `duplex-core` for descriptors and wire values,
`duplex-transport` for the hub, input and writer, and `duplex-channel` for sessions and exchanges.
TypeScript and .NET provide transport security in `duplex-security`. Rust enables it with the `security` feature of
`duplex-transport`, which the driver crates forward. Rust and TypeScript add `duplex-relay` for relays.

| Concern        | Rust                                                                                                                                                                           | TypeScript                                                                                                                                                   | .NET                                                                                                                                                                             |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Opening        | [duplex-client](../libs/duplex/rs/duplex-client/src/handshake/request.rs)                                                                                                      | [ClientRole](../libs/duplex/ts/duplex-client/src/role.ts)                                                                                                    | [ClientChannel](../libs/duplex/dotnet/duplex-client/src/Channel.cs), [ClientConnector](../libs/duplex/dotnet/duplex-client/src/Connector.cs)                                     |
| Accepting      | [Listener](../libs/duplex/rs/duplex-provider/src/listener/policy.rs)                                                                                                           | [OpenAcceptance](../libs/duplex/ts/duplex-provider/src/connection/acceptance.ts)                                                                             | [ProviderChannel](../libs/duplex/dotnet/duplex-provider/src/Channel.cs), [OpenAcceptance](../libs/duplex/dotnet/duplex-provider/src/Handshake/Acceptance.cs)                     |
| Session        | [ChannelEndpoint](../libs/duplex/rs/duplex-channel/src/channel/endpoint/state.rs), [SessionLifecycle](../libs/duplex/rs/duplex-channel/src/channel/lifecycle/session/state.rs) | [ChannelEndpoint](../libs/duplex/ts/duplex-channel/src/endpoint/registration.ts), [Connection](../libs/duplex/ts/duplex-channel/src/connection/lifecycle.ts) | [ChannelLifecycle](../libs/duplex/dotnet/duplex-channel/src/Connection/Lifecycle.cs), [SessionRetirement](../libs/duplex/dotnet/duplex-channel/src/Connection/End/Retirement.cs) |
| Exchanges      | [ExchangeStore](../libs/duplex/rs/duplex-channel/src/exchange/store/registry.rs), [handles](../libs/duplex/rs/duplex-channel/src/exchange/handles/mod.rs)                      | [Inbound](../libs/duplex/ts/duplex-channel/src/flows/inbound/flow.ts) and [outbound](../libs/duplex/ts/duplex-channel/src/flows/outbound/flow.ts) flows      | [ExchangeStore](../libs/duplex/dotnet/duplex-channel/src/Exchange/Store.cs), [WriteQueue](../libs/duplex/dotnet/duplex-channel/src/Exchange/Output/WriteQueue.cs)                |
| Channel output | [ChannelOutput](../libs/duplex/rs/duplex-channel/src/channel/output/state.rs)                                                                                                  | [ChannelOutput](../libs/duplex/ts/duplex-channel/src/output/frames.ts), [ChannelCapacity](../libs/duplex/ts/duplex-channel/src/output/capacity.ts)           | [NotificationSender](../libs/duplex/dotnet/duplex-channel/src/Output/Sender.cs), [NotificationDrain](../libs/duplex/dotnet/duplex-channel/src/Output/Notifications/Drain.cs)     |
| Dispatch       | [DispatchQueue](../libs/duplex/rs/duplex-transport/src/dispatch/queue.rs)                                                                                                      | [TransportDispatch](../libs/duplex/ts/duplex-transport/src/dispatch/transport.ts)                                                                            | [FragmentOrder](../libs/duplex/dotnet/duplex-transport/src/Dispatch/Order.cs), [ReadPressure](../libs/duplex/dotnet/duplex-transport/src/Dispatch/Pressure.cs)                   |
| Capacity       | [WriteCapacity](../libs/duplex/rs/duplex-transport/src/output/capacity/state.rs)                                                                                               | [WriteCapacity](../libs/duplex/ts/duplex-transport/src/output/capacity/state.ts)                                                                             | [TransportCapacity](../libs/duplex/dotnet/duplex-transport/src/Output/Capacity.cs), [WriteWakeups](../libs/duplex/dotnet/duplex-transport/src/Output/Waiting/Wakeups.cs)         |
| Ordered output | [BatchStorage](../libs/duplex/rs/duplex-transport/src/output/batch/storage.rs)                                                                                                 | [Egress](../libs/duplex/ts/duplex-transport/src/output/batch/egress.ts)                                                                                      | [Egress](../libs/duplex/dotnet/duplex-transport/src/Output/Batching/Egress.cs)                                                                                                   |
| Submission     | [RecordSubmission](../libs/duplex/rs/duplex-transport/src/output/submission/record.rs)                                                                                         | [RecordSubmission](../libs/duplex/ts/duplex-transport/src/output/submission/record.ts)                                                                       | [BatchSender](../libs/duplex/dotnet/duplex-transport/src/Output/Sender.cs)                                                                                                       |
| Relay          | [Relay](../libs/duplex/rs/duplex-relay/src/task/future.rs)                                                                                                                     | [Relay](../libs/duplex/ts/duplex-relay/src/route.ts), [RelayRegistration](../libs/duplex/ts/duplex-transport/src/forwarding/registration.ts)                 | Not supported                                                                                                                                                                    |

Dependencies point one way. Transport never imports a strategy implementation other than the ordered planner:

```text
duplex-client, duplex-provider ──→ duplex-channel ──→ duplex-transport ──→ duplex-core
                                     duplex-relay ──→ duplex-transport, duplex-local-messaging

duplex-transport ──→ duplex-strategy-batch ──→ duplex-strategy
       └─────────────────────────────────────→ duplex-strategy
                  duplex-strategy-snapshot ──→ duplex-strategy
                    third-party strategies ──→ duplex-strategy
```

.NET has neither `duplex-relay` nor `duplex-local-messaging`.

Each role package also depends on its sender contract and batch policy: `duplex-client-strategy` and
`duplex-client-strategy-batch`, or `duplex-provider-strategy` and `duplex-provider-strategy-batch`.
`duplex-client-strategy-snapshot` and `duplex-provider-strategy-snapshot` add typed offers over
`duplex-strategy-snapshot`. No role or channel package depends on them.

## Writing

### Admission

Let `T` be the 16 MiB threshold, `P` the bytes pending in all strategies, `O` ordered output and `D` the bytes the driver
reports as queued. Each byte is charged once: selection moves it from `P` to `O`, submission from `O` to `D`.

| Operation                   | Admit when                                               | Notes                                                                                                                |
| --------------------------- | -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Ordered frame               | `P + O + D < T` before encoding                          | The frame limit is checked separately. A frame over it is truncated; earlier frames stay intact.                     |
| Relay batch                 | `O + D = 0`, or `P + O + D + batch ≤ T`                  | Decided once for the whole batch, before the first slice or alias changes.                                           |
| Strategy offer, growing     | `P′ < T` and `P′ + O + D ≤ T`, with `P′ = P − old + new` | A waiting endpoint has priority. Rust and TypeScript also check reservations. Refusal leaves the old value in place. |
| Strategy offer, not growing | The binding, key and previous handle are valid           | Needs no additional capacity.                                                                                        |

The relay exception for empty output applies even while a manual strategy retains bytes. Without it, a batch could wait
for bytes that nothing will flush. A batch that only this exception can admit does not reserve space, so its siblings
continue to write. Never flush or evict another strategy's data to make room.

A driver's hard limit is a separate check. A record that exceeds it ends the transport with `Overload`.

### Scheduling and capacity across policies

**Order within a channel.** When capacity returns, a pending handshake control, acceptance or final `Close` goes first.
Otherwise the channel writes deferred credit, cancellations and rejections, then preconnection messages, then responses
and stream items. A new send cannot pass any of these. Flush timers of a strategy never delay protocol frames.

**Order between channels.**

All three runtimes rotate waiting endpoints. Each gets one admission per turn while another endpoint waits. A new
direct send that would bypass another endpoint fails with `Overload`. A lone writer can continue while space remains.

- **Rust and TypeScript:** a relay batch that does not fit on its turn can reserve the next space. Rust also rotates
  between a channel's waiting futures and grants the write before waking the selected future. TypeScript offers
  response builders a turn after ordinary writes.
- **.NET:** admitting a response builder consumes its turn before the builder runs. If a round admits work and ends
  with both space and waiting channels, the hub schedules the next round without waiting for another driver signal.

**Wakeups.** A driver that promises a notification is never polled. TypeScript also suspends
[capacity polling](../libs/duplex/ts/duplex-transport/src/output/capacity/wakeup.ts) while a tracked write is pending.
Otherwise one 10 ms timer covers every waiter of the transport. Flush and expiry deadlines of strategies run
independently of capacity, including while output is blocked.

**Ordered output and strategies.** Ready strategies rotate after each successful selection, and ordered output gets a turn
between selections. The planner arranges committed frames only. It proposes ranges; core checks them and writes headers,
aliases and fragment flags. When a relayed fragment is split again, only the last piece of the fragment that ended the
original message carries the final flag.

### Submission and completion

All three runtimes submit one record at a time under the
[completion contract](../libs/duplex/SPEC.md#driver-completion). The states are `Idle`,
`Submitting` and `Pending`; .NET adds `Preparing` while it seals the record:

- A synchronous reply during `submit` can add ordered output. It cannot start a second submission.
- The transport ignores stale and duplicate sequence numbers. A driver that receives a synchronous acknowledgement
  returns `Complete`. Calling the completion callback for the current sequence during `submit` ends the transport with
  `ConnectionLoss`.
- A disconnect during `submit` takes precedence over the returned result. A submitted record is never sent again.
- In .NET, the writer commits a batch before `ISecureSession.Seal` runs. If sealing fails, the transport closes as
  `Insecure` and propagates the exception. An earlier disconnect keeps its original reason.
- Rust installs a driver's input in [`Driver::start`](../libs/duplex/rs/duplex-transport/src/driver/contract.rs), which
  `PreparedTransport::start` calls after the application has registered its endpoints. Nothing is submitted earlier.
  .NET does the same with [`IDriver.Start`](../libs/duplex/dotnet/duplex-transport/src/Driver/IDriver.cs) and `PreparedTransport.Start`.
- A driver can report the available bytes and the maximum size for one record, through `Driver::record_capacity` in
  Rust, `recordCapacity` in TypeScript and `IRecordCapacity` in .NET.
  The writer accounts for security overhead before submission. If a record fits only after space is released, it
  keeps the planned ranges in ordered output and waits. .NET requires security used with such a driver to implement
  `IBatchOverhead`. The HTTP provider releases replay space on acknowledgement;
  the browser WebSocket driver and TypeScript's `ws` driver check `bufferedAmount` on the shared capacity timer. If a
  record exceeds the maximum, the driver rejects it and ends the transport with `Overload`.
- Rust calls `Driver::handle_end` once at shutdown. At clean EOF,
  endpoints without a pending peer `Close` disconnect immediately. The callback runs when the remaining deliveries
  finish. The WebAssembly worker driver detaches its listeners and signals the peer even if a read is paused.
  Receiving a peer disconnect never triggers a disconnect echo.
- A relay receipt completes once its route has no bytes left in ordered output or the pending record. Later records of
  other channels do not delay it.

| Driver                                 | Mode      | Completes when                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| -------------------------------------- | --------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust stream, process                   | Tracked   | The [write task](../libs/duplex/rs/duplex-transport-stream/src/driver/task/writer.rs) has written and flushed the record                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Rust WebSocket, native                 | Tracked   | The [send task](../libs/duplex/rs/duplex-transport-websocket/src/native/task/sender.rs) has written and flushed the record                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Rust port                              | Tracked   | The receiver has [acknowledged the batch](../libs/duplex/rs/duplex-transport-worker/src/port/tasks.rs)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Rust memory                            | Tracked   | The [peer transport](../libs/duplex/rs/duplex-transport-worker/src/local/driver.rs) has received the record                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Node stream                            | Tracked   | The [final write callback](../libs/duplex/ts/duplex-transport-stream/src/output/completion.ts) runs. The stream's `'drain'` event only reports capacity.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Node WebSocket (`ws`)                  | Tracked   | The [send callback](../libs/duplex/ts/duplex-transport-websocket/src/io/sender.ts) runs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Worker port                            | Tracked   | The other side has acknowledged it, in [TypeScript](../libs/duplex/ts/duplex-transport-worker/src/port/connection.ts) and [Rust WebAssembly](../libs/duplex/rs/duplex-transport-worker/src/web/message_port/driver.rs)                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| .NET stream                            | Tracked   | The record is [written and flushed](../libs/duplex/dotnet/duplex-transport-stream/src/Output/Writer.cs), or written directly if it is small and the TCP socket is writable                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| .NET WebSocket                         | Tracked   | [`SendAsync`](../libs/duplex/dotnet/duplex-transport-websocket/src/Output/Sender.cs) completes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| .NET port                              | Tracked   | The peer transport has received it and its [receipt](../libs/duplex/dotnet/duplex-transport-worker/src/Port/Driver.cs) has run on the sender's hub                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Browser WebSocket, HTTP on either side | Untracked | Never. In TypeScript, [WebSocket](../libs/duplex/ts/duplex-transport-websocket/src/driver.ts), [HTTP client](../libs/duplex/ts/duplex-client-driver-http/src/driver.ts), [HTTP server](../libs/duplex/ts/duplex-provider-driver-http/src/driver.ts); in Rust, [WebSocket](../libs/duplex/rs/duplex-transport-websocket/src/web/driver.rs), [HTTP client](../libs/duplex/rs/duplex-client-driver-http/src/driver.rs), [HTTP server](../libs/duplex/rs/duplex-provider-driver-http/src/driver.rs); in .NET, [HTTP client](../libs/duplex/dotnet/duplex-client-driver-http/src/Driver.cs), [HTTP server](../libs/duplex/dotnet/duplex-provider-driver-http/src/Session/Connection.cs) |

Relays and `drain` require tracked completion. An untracked driver carries ordinary channels only.

**.NET** drivers return a [`Submission`](../libs/duplex/dotnet/duplex-transport/src/Driver/Submission.cs) from `IDriver.Submit` and report a
pending record through [`IDriverReceiver.CompleteWrite`](../libs/duplex/dotnet/duplex-transport/src/Driver/IDriverReceiver.cs), from
any thread. Capacity is separate: `IQueuingDriver` reports queued bytes and
[`IWriteNotifications`](../libs/duplex/dotnet/duplex-transport/src/Driver/Pressure/IWriteNotifications.cs) promises one
`ResumeWrites` call. `Transport.OnShutdown` follows the last channel and the completion of tracked output; an untracked
driver can still have accepted output to write. Relays and a public drain are
[outside the .NET scope](../libs/duplex/dotnet/README.md#roles-and-scope).

## Relays

```text
Idle -> Waiting for capacity -> Forwarding all slices -> Awaiting completion -> Idle
```

- Each direction has one batch in flight. The source is acknowledged after the destination driver completes the last
  record containing its data, never after a copy into ordered output.
- Towards the port, the relay suspends transport reads until the port acknowledges, and resumes them exactly once,
  including on disconnect. All channels of that transport wait. If the driver cannot pause and delivers a second batch,
  only that relay closes with `Overload`.
- If the source ends while a batch is in progress, the relay finishes the batch, sends one `Close` if the connection is
  still active, and stays registered until that completes. A physical failure discards both and wakes the sender.
- A relay forwards committed bytes. It has no exchange table, codec or delivery strategy.
- In Rust, `PortSender::send` waits until the previous batch is acknowledged. Cancelling the wait submits nothing.
  `PortReceiver::receive` acknowledges on receipt and suits a final consumer. A bridge calls `receive_pending()`, forwards,
  flushes, then acknowledges. Dropping an unacknowledged batch closes that direction. Run
  [one loop per direction](../libs/duplex/README.md#relay-ports-and-writer-completion), since one loop awaiting a write
  blocks the reverse path.

Two relay chains can each wait for the other side to read. Local fairness cannot resolve that; use cancellation or an
operation deadline. Per-route credit on the wire would need a protocol change.

## Input and dispatch

The [incoming processing rules](../libs/duplex/SPEC.md#incoming-processing) apply to all three runtimes. Three ownership
rules support them:

- The transport stores opaque work in arrival order. The channel decides whether the item at the head runs, waits for
  capacity or is rejected with `Overload`. A cancelled request retains its input slot until dispatch, and the slot is
  released exactly once.
- Only an incomplete **notification** reserves a position. It receives a mark, and only its own completed message enters
  there. Completing or discarding a mark releases the work up to the next open mark. A mark of an ended session cannot
  release a later one.
- A transport pauses reads when too many messages are ready. Rust and TypeScript also pause reads while a relay waits
  for its port. Only the message count can trigger rejection of an unstarted request.

.NET also tracks the [buffers retained by runnable work](../libs/duplex/dotnet/duplex-transport/src/Input/Retention.cs).
Each backing array counts once, even when several frames share it. The byte limit pauses reads above 1 MiB and releases
that pause below 256 KiB. Work behind a fragment or waiting for write capacity needs the peer to make progress, so it
cannot trigger a byte pause. Releasing a fragment or resuming dispatch makes the bytes count again.

On a clean end of stream between records, a local channel that has already received a matching `Close` finishes
dispatching earlier complete notifications and replies before publishing the close event. The transport rejects new
traffic immediately. Other channels disconnect, releasing any incomplete fragments that were blocking dispatch.
The same hub budgets apply until the last close event. A truncated record, read error or local abort can interrupt
these deliveries.

## Sessions and exchanges

### Identity

Wire IDs repeat. Work that can outlive a call captures an identity that cannot, and checks it before touching state:

| Runtime    | Session identity                                                                                                           | Exchange identity                                       |
| ---------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| Rust       | A generation number, assigned on installation. Opening attempts have their own number.                                     | A generational key; the wire ID is a separate field     |
| TypeScript | The `Session` object, compared by reference                                                                                | The flow object. Late results return through that flow. |
| .NET       | The [`ActiveSession`](../libs/duplex/dotnet/duplex-channel/src/Connection/Session/Active.cs) object, compared by reference | The exchange object, checked on removal                 |

Repeat the check after anything that can run application or driver code: a codec, a capacity query, an entropy source, a
submission, a strategy callback or an event subscriber. On a mismatch, stop without touching the new session's queue,
credit or timers, and fail an uncommitted send with the channel's end reason.

### Acceptance and end

- **Accept:** retain one attempt until its `Ack` commits. A wakeup resumes with the prepared reply; it does not repeat the
  decision, codec or entropy call. Install the session after the commit and **before** a flush can reach the driver, since
  a peer can reply synchronously. Then send queued messages, and publish the activation only if the session is still
  current.
- **Accept in Rust:** [`Transition::commit`](../libs/duplex/rs/duplex-channel/src/endpoint/transition/role/provider.rs)
  returns a [`Commit`](../libs/duplex/rs/duplex-channel/src/endpoint/transition/session.rs). `Installed` means that the
  session was installed, although a callback can already have ended it. `Stale` means that the attempt ended or was
  replaced and nothing was sent. After `WaitForCapacity`, keep the prepared `Ack` and call `request_capacity`. After
  `EncodingFailure` the attempt is still current and can be refused.
- **End:** detach the session's queues, credit, fragments, deadlines and exchanges before calling application code. That
  code can already queue messages for the next session, so never clear the queue a second time. Publish the end before a
  provider listens again. A final close during that event suppresses the relisten.
- **Final close:** the endpoint stays attached until `Close` commits or the transport ends, even after the application
  has dropped the channel.

### Responses

An active exchange retains at most one pending result or builder until it commits, is cancelled or the session ends. A
builder runs only once capacity is available. Each builder belongs to its exchange, so a waiting handler on one channel
does not block another. After the commit the writer owns the bytes, and a later cancellation has no effect.

### Rust: borrows and drops

- End a store borrow before calling a handler, hook, waker or driver, or dropping a captured response. Each of these can
  re-enter the channel. Return the waker or value from the borrowed section and act on it afterwards.
- [`FrameWrite`](../libs/duplex/rs/duplex-transport/src/output/batch/outbox/write.rs) moves the buffer out of storage
  while a codec runs. A failure or unwind truncates the unfinished frame and returns the buffer.
- Dropping the last `Channel` closes it. The transport retains the endpoint; handles, timers and drivers refer to it or
  the transport through `Weak`. Channel and transport state stays single-threaded (`Rc`/`Weak`); only the port's
  [`PortSlot`](../libs/duplex/rs/duplex-local-messaging/src/slot/port.rs) uses `Arc<Mutex<_>>` and drops its
  lock before waking.
- Dropping a `PreparedTransport` before `start` ends its transport and every channel registered on it with `ClosedChannel`.
- Each exchange handle releases only its own share, once. Dropping a waiting write withdraws its waker and any grant.
- Sessions are invalidated before pending responses are dropped, because dropping a responder can send a rejection.
- [`Teardown`](../libs/duplex/rs/duplex-transport/src/lifecycle/teardown.rs) runs every cleanup step before resuming the first
  panic (discarding it if already unwinding), and
  [`Turn`](../libs/duplex/rs/duplex-transport/src/dispatch/turn.rs) restores the hub count and requeues remaining
  ready work on unwind.

### TypeScript: flows and state

- Flows are divided by who started the request. An inbound flow writes response items and an outbound flow reads them, so
  one object owns both halves of a cancellation.
- A flow reaches its channel only through its [inbound](../libs/duplex/ts/duplex-channel/src/flows/inbound/host.ts) or
  [outbound](../libs/duplex/ts/duplex-channel/src/flows/outbound/host.ts) host. Streams know neither flows, routers,
  timers nor the transport.
- A builder slot covers only the synchronous `build` call and is released in `finally`. Middleware can still replace the
  value after `await next()`, so capacity is checked again before the response is written.
- [`ChannelEmitter`](../libs/duplex/ts/duplex-channel/src/endpoint/events.ts) queues state and health changes separately.
  Each queue publishes nested changes in order. The state queue skips superseded open or active states. Teardown
  snapshots outgoing and incoming flows before ending them and routes cleanup failures through `handleError` so
  remaining steps still run.
- Parts of a channel receive the narrow views in
  [`endpoint/access.ts`](../libs/duplex/ts/duplex-transport/src/endpoint/access.ts), not the transport.

### .NET: threads and exceptions

- One monitor in [`HubMailbox`](../libs/duplex/dotnet/duplex-transport/src/Scheduling/Mailbox.cs) protects posted tasks, timers
  and the stop state. The check before waiting covers all of them and pending flushes, so no wakeup is lost. Tasks and
  timer callbacks run after the monitor is released.
- Everything else belongs to the [hub's owner thread](../libs/duplex/dotnet/duplex-transport/src/Scheduling/Execution/Owner.cs).
  Operations that other threads may call claim their slot atomically and post to the hub.
- No hub lock crosses into driver I/O. [`StreamDriver`](../libs/duplex/dotnet/duplex-transport-stream/src/Driver.cs)
  bounds reader-to-hub handoff (8 records or 256 KiB), takes ownership of each array passed to `IDriver.Submit`, and counts
  the batch being written in `QueuedBytes`.
- A codec writes into its endpoint's scratch buffer inside a
  [frame transaction](../libs/duplex/dotnet/duplex-transport/src/Endpoint/Transaction.cs). A commit copies the frame into ordered
  output. Leaving without one discards the frame, and a stale transaction cannot end a later one.
- An I/O, socket, timeout or invalid-operation exception from the driver itself disconnects the transport without a
  retry. An exception from a nested application callback propagates to the caller instead.
- Cleanup runs every step before it rethrows a failure of a strategy, driver or subscriber.

## Delivery strategies

Ordinary sends are ordered and never pass through a strategy. A prompt send is an ordered send that requests an earlier
flush. Only an explicit offer of a notification declared `snapshot by` can be replaced before it commits.

| Traffic                                   | Use                       | While the destination is blocked                    |
| ----------------------------------------- | ------------------------- | --------------------------------------------------- |
| Transactions, entity creation and removal | Ordered send              | Senders wait or receive `Overload`                  |
| Button presses and other discrete input   | Prompt send               | Every accepted event stays in order                 |
| Current position of an entity             | Snapshot, keyed by entity | A newer value replaces the pending one              |
| Relative change, such as `MoveBy(dx, dy)` | Ordered send              | Never replaceable, since it depends on earlier ones |

Before sending an event that depends on a snapshot or removes its entity, invalidate the key. If entity IDs are reused,
the key must distinguish the old entity from the new one. A prompt flush cannot avoid TCP head-of-line blocking or an earlier fragmented
message; use a separate transport for an independent deadline.

### Strategy contract

Interfaces: [Rust](../libs/duplex/rs/duplex-strategy/src/delivery/policy.rs),
[TypeScript](../libs/duplex/ts/duplex-strategy/src/delivery/strategy.ts),
[.NET](../libs/duplex/dotnet/duplex-strategy/src/Delivery/IDeliveryStrategy.cs).
[Registration examples](../libs/duplex/README.md#custom-delivery-strategies) and the
[required behavior](../libs/duplex/SPEC.md#delivery-strategies) are documented separately.

1. **Bind.** Register one instance per strategy type and transport. Each binding belongs to one connection. The strategy
   receives a new binding ID and its options, and returns the largest encoded frame it accepts. In Rust, a
   `ClientSender` or `ProviderSender` creates the binding and checks its session on every operation.
2. **Offer.** The runtime encodes the value, advances due deadlines, then passes the key, size and time. The strategy
   refuses it or requests storage once, optionally naming the handle to replace. The writer retains the bytes.
   In Rust, update the index after storage succeeds. In TypeScript, call `offer.store(commit, previous?)`.
   In .NET, call `offer.Store(commit)` for a new frame or `offer.Store(commit, previous)` for a replacement.
   Update the index, deadline and readiness in `commit(handle)`. Transport calls it synchronously after the
   strategy returns and final admission succeeds. A refused offer never invokes `commit`. If the callback must
   reject a changed proposal, do so before changing strategy state.
3. **Schedule.** Report readiness and the next absolute deadline. `advance` discards expired handles; `flush` makes the
   pending values of a binding eligible.
4. **Select.** Pass handles to `include` in priority order. Remove an `Accepted` handle, retain a `Blocked` one and try
   another, and stop on `Full`.
5. **Cancel.** Return the matching handle on invalidation. On release, drop everything belonging to the binding.

Strategies are trusted synchronous code. Do not retain callbacks, re-enter the transport or report readiness without an
eligible handle. A strategy cannot use another strategy's handles, write bytes or bypass admission.

In TypeScript, if `select` throws after `include` accepts a frame, that frame remains ordered for submission.
An inline exception reaches its caller. For deferred `select` or `advance` calls, install a handler with
`handleError.add(strategy, handler)` from `@typeport/handle-error`. Return `true` to mark the error handled.
Transport logs an unhandled error to the console. If the handler throws, Transport logs both errors.

An overdue deadline that remains unchanged after `advance` cannot keep scheduling immediate callbacks. A successful
selection can expose another handle with the same deadline. The writer then reconsiders that strategy's deadline, even
when the clock has not advanced. A blocked selection or a handle belonging to another strategy does not count as
progress. Report a future deadline for work that needs to wait for time to pass.

[Keyed snapshots](../libs/duplex/SPEC.md#keyed-snapshots) are the strategy supplied with Duplex. The
[declaration rules](protocols.md#snapshot-notifications) cover keys and protocol versions.

## Bounded storage

| Storage                            | Bound                                                                                          | Released                                            |
| ---------------------------------- | ---------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| Ordered output and driver bytes    | 16 MiB admission threshold, shared with strategies                                             | Submission, then driver progress                    |
| Strategy values                    | Keys, frame size and bytes per binding and transport                                           | Replacement, selection, expiry, invalidation or end |
| Preconnection messages             | Queue limit per channel                                                                        | After `Ack`, or at the end                          |
| Deferred credit                    | One sum per live stream and direction                                                          | Written, or the stream ends                         |
| Deferred cancellations, rejections | At most one per exchange; rejections have a [limit](../libs/duplex/SPEC.md#sending-and-limits) | Written, or the session ends                        |
| Relay                              | One batch per direction                                                                        | Local completion or port acknowledgement            |
| Incoming messages                  | Item limit per channel                                                                         | Dispatch                                            |
| Responses                          | One result or builder per active exchange                                                      | Commit, cancellation or end                         |

Item limits do not bound bytes. A limit on retained bytes would need its own policy for input buffers and decoded values.

## Earlier designs

These describe proposals and past measurements. Paths and behavior in them can differ from the current source.

- Rust, TypeScript and .NET core designs, written against `35e8816`:
  `git show b52b649:docs/duplex-core/{rust,typescript,dotnet}.md`. Read their baseline sources with
  `git show 35e8816:<path>`.
- The original flow-control proposal, with its probes, benchmarks and world-loading simulation:
  `git show b52b649:docs/duplex-flow-control.md`. Its baselines are the tree `f955c06` and the commit `e7943c1`.
