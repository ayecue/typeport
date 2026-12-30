# Duplex core

## Scope

Duplex multiplexes versioned request/response and streaming protocols over message or stream transports.

Every core implementation provides:

- [`core/`](core/): binary layouts and error codes.
- This specification: transport and message behavior.
- [Scenarios](../../tests/duplex/scenarios/): required executable behavior.
- [Binary fixtures](../../tests/duplex/fixtures/binary.json): the binary encodings of the fixture definitions' values and of batches.

The newest core version is normative. Every core version must remain able to read batch and frame headers, routes, and the handshake.

## Runtime

- A **driver** provides I/O, randomness and optional read pausing. Rust drivers supply a scheduler. TypeScript transports select a scheduler through `TransportOptions.scheduler`. In .NET the hub owns timers.
- A **transport** is one connection shared by channels. It authenticates and routes incoming batches and batches outgoing frames.
- A **hub** schedules all transports on its thread. Channel state changes and handler entry run on that thread. In .NET, continuations may run elsewhere; operations allowed from other threads return to the hub before touching channel state.
- A **relay** may connect a channel running on another thread or worker. It forwards only that channel's slices.

In Rust and TypeScript each direction of a relay has one data batch in flight. A port sender waits for acknowledgement before sending another batch. Before forwarding any slice, the transport writer checks the entire source batch against the byte budget remaining after ordered output, pending strategy bytes and driver bytes. When ordered output and driver bytes are both zero, the writer can admit one batch even if it exceeds the remaining budget. Driver size limits still apply.

Each waiting endpoint gets one admission per turn. Deferred response builders participate in this rotation. New direct sends can fail with `Overload` while another endpoint is waiting, even if the driver has just freed space. If a relay batch cannot fit on its turn, the writer can reserve the next available space for it. If pending strategy data alone prevents the batch from fitting, the relay waits without reserving space so other writers can proceed. Already admitted output continues to drain. The writer resumes an interrupted bundle pass at the next bundle, even if the first bundle receives more writes in the meantime.

Rust rotates write grants among waiting response and stream futures on each channel. It reserves the next write before waking the selected future. Keep polling the future or drop it. Async stream sends wait for both credit and transport capacity before consuming credit. Dropping the waiting send releases its reservation. Synchronous sends can report `Overload` while another writer has a reservation.

The relay acknowledges a batch after the driver completes the last record containing data from that batch. Unrelated later records do not delay acknowledgement. A relay preserves fragment boundaries and flags across hops.

In the other direction the relay pauses transport reads until the port acknowledges the batch. All channels sharing that reader can be delayed. If a driver supports write completion but cannot pause reads and delivers another batch for the same relay before acknowledgement, that relay closes with `Overload`. Use a directly attached channel when the driver cannot suspend reads reliably.

Rust port writers await `sender.send(&batch)` and can await `sender.flush()` to observe consumption. A bridge uses `take_pending()` and calls `acknowledge()` after the destination sender's flush succeeds. Dropping an unacknowledged batch closes that direction. `receive()` acknowledges on receipt and is suitable for a final consumer. JavaScript message ports use TypeScript `PortDriver` or Rust WebAssembly `PostMessageDriver`. They acknowledge each batch locally with `duplex:received` and report relay shutdown with `['duplex:disconnected', reason]`. Upgrade both ends of a worker link together. These controls are local to the port and do not change the network protocol.

Port transports receive and acknowledge batches even before the first channel attaches and after the last channel detaches. Disposing of a WebAssembly port transport signals disconnection so that a relay can resume shared reads.

In TypeScript, share one transport across channels on the same port. A new `PortDriver` can bind to an idle port after the previous transport detaches its channels and drains its writes. This ends the previous transport locally with `ConnectionLoss`. An active transport, a secure session or paused reads prevent replacement.

A relay follows the channel's current connection from forwarded frames: an `Ack` establishes it and a matching `Close` ends it. On graceful shutdown the relay finishes the admitted batch and sends a final `Close` if the connection is still active. The endpoint stays registered until local completion or transport failure. In Rust, keep polling the relay until it completes. It closes the connection on each remaining side as follows:

| Event | Peer of the transport | Relayed side |
|---|---|---|
| Relayed side disconnects without a reason | `ConnectionLoss` | Disconnected |
| TypeScript port reports `duplex:disconnected` with a reason | Reported reason | Disconnected |
| Transport closes the channel | Transport's reason | Transport's reason |
| Transport disconnects | Already disconnected | `ConnectionLoss` |

### Driver completion

Every driver declares its completion mode (`Driver::COMPLETION` in Rust, `writeCompletion` in TypeScript, `IDriver.WriteCompletion` in .NET). The transport calls `submit(record, sequence)` (`IDriver.Submit` in .NET) with a unique local sequence for each tracked submission, including handshake records. Untracked drivers ignore the sequence. The transport makes no other submission while the call is active or the record is pending. The sequence never appears on the wire.

| Mode | Result | Driver contract |
|---|---|---|
| Tracked | `Complete` | Transmission completed before `submit` returned. A synchronous write callback must produce this result on success. |
| Tracked | `Pending` | After returning, report completion once with `WeakTransport::complete_write(sequence)`, `Receiver.completeWrite(sequence)` or `IDriverReceiver.CompleteWrite(sequence)`, or disconnect. |
| Untracked | `Untracked` | The driver took ownership of the batch and supplies no completion. Only ordinary channels can use this mode. |
| Either | Rust `Submission::Failure(reason)`, TypeScript `Submission.fail(reason)`, .NET `Submission.Fail(reason)` | End the transport with that reason, including `Overload` for a hard limit. Never retry a submitted record. |

Ignore stale and duplicate completion numbers. A matching completion during `submit`, an outcome incompatible with the mode, or sequence exhaustion ends the transport with `ConnectionLoss`. If the transport ends inside `submit`, preserve that first reason and ignore the return value. A writable notification only reports capacity. Relays and `drain` require tracked submission.

Rust streams and WebSockets complete after flushing the record. Node streams and `ws` sockets complete on the final write callback. .NET streams complete after a direct socket write or a stream write and flush. .NET WebSockets complete when `SendAsync` succeeds. Worker ports complete on local acknowledgement. HTTP and browser WebSocket drivers currently support ordinary channels only.

Rust and TypeScript expose relays and `drain`. A successful drain confirms local transmission; it gives no guarantee that the remote application processed the message. Keep the transport and runtime active through drain. Dropping the last owner of a Rust port aborts unfinished writes. A physical disconnect aborts pending output.

Drain includes deferred channel output, submitted relay batches and the relay's final `Close` record. It does not wait for application handlers that have yet to produce a response. Dropping the Rust drain future or aborting the signal passed to TypeScript `drain(signal)` cancels only that caller's wait.

On a disconnected transport, Rust `try_spawn_channel` returns `RelayError::Disconnected(reason)` before calling the port callback and TypeScript `Relay.attach` throws a channel-end error before creating a port.

### HTTP transport

The client serializes POSTs to the configured base path. Each body contains binary records with a varuint byte length followed by a Duplex batch (`application/octet-stream`). On the initial POST the client sends `duplex-received: 0`, omits `duplex-transport` and supplies at least one record. The provider prepares a transport and registers its endpoints before delivering the first record. A successful initial response includes `duplex-transport`, a 16-byte identifier encoded as 32 hexadecimal digits. The client includes that identifier in every subsequent request. A POST whose outcome is unknown must never be retried on the same connection.

The provider assigns consecutive unsigned 64-bit sequence numbers to downstream batches, starting at one. It must end the connection before reusing a number. The client delivers the next sequence once, ignores duplicates and never advances across a gap. Each request carries the last contiguous sequence in `duplex-received` as unsigned decimal digits. Parse the entire value without rounding, accepting outer whitespace and an optional leading `+`. A missing, invalid or overflowing value selects cursor zero without acknowledging anything. A valid zero is an explicit cursor.

| Flavour | Downstream records |
|---|---|
| `http` | Long-poll GET at the base path. Both GET and POST responses may contain binary records. `204` has no body. |
| `http_stream` | GET at `<base>/stream` returns an `application/octet-stream` body. A single zero byte is a heartbeat at a record boundary. |
| `sse` | GET at `<base>/events` returns UTF-8 `text/event-stream`. Emit `: open\n\n` initially, `: alive\n\n` for a heartbeat and `id: <sequence>\ndata: <base64>\n\n` for each batch, using decimal IDs and standard Base64. |

Binary downstream records contain `varuint(length) + varuint(sequence) + batch`. The length includes the encoded sequence. HTTP chunks may split either varuint or the batch. POST responses in the two streaming modes carry no records. Disable caching of delivery responses and transformation of binary streams. When cross-origin access is enabled, preflight must allow the transport headers and responses must expose `duplex-transport`.

When an `http_stream` or `sse` GET ends cleanly, open another GET with the same transport ID only if the contiguous receive cursor advanced during that response. Otherwise report clean EOF to the transport. Heartbeats and duplicate records do not advance the cursor. This rule does not apply to long polls.

The provider returns `400` for an empty initial POST, invalid identifier or malformed framing, `404` for an unknown route or transport, `413` for an oversized body and `503` for an unavailable session. Overlapping reads may return the same accepted record. Local handoff reduces outstanding bytes; only the peer cursor releases the retained records. Bound retained storage even after handoff. Refused sends never enter that storage. The HTTP sequence is independent of local write completion.

### Incoming processing

1. **Read:** Authenticate and parse each batch. Apply control frames, credit, cancellation, responses, and immediate rejections. Do not decode message bodies yet.
2. **Handle:** After reading the whole batch, decode, validate, and invoke handlers in arrival order. Process at most 1024 messages or 1 ms per task, fairly across transports.
3. **Write:** Commit complete response frames to the transport outbox in write order. Until commit, keep the encoded bytes isolated from committed output. TypeScript and .NET use private staging buffers. If the exchange or session ends during encoding, discard the uncommitted frame. Cancellation and timeout cannot retract a committed frame.

A response, rejection, or response stream item is delivered to its caller only after every notification the same peer sent before it has been handled. A fragmented notification takes its place in arrival order at its first fragment, ahead of whatever arrives after it on any channel. Credit, cancellation, and control frames remain immediate.

Pause transport reads above 4096 messages ready for dispatch and resume below 1024. Exclude work behind an incomplete fragment from those two counts: dispatch needs further reads to complete that fragment. If writes are also blocked, reject unstarted unary requests at the front of the queue with `Overload` until reads can resume or write capacity returns. Otherwise both peers could wait for each other to read indefinitely. A disconnected or insecure transport closes all its channels with that reason.

.NET also pauses reads when runnable messages retain more than 1 MiB of backing buffers and releases that pause below 256 KiB. Count each buffer once. Exclude work behind incomplete fragments and work waiting for write capacity, and count it again when it becomes runnable. Byte pressure alone never causes rejection.

Requests and notifications share the channel's incoming message limit, including work behind an incomplete fragment. Each occupies a slot until dispatch, even if the request is cancelled earlier. At the limit, reject new requests with `Overload`. A notification has no response, so a notification that exceeds this limit closes the channel with `Overload`. These limits also apply when the driver cannot pause.

## Wire format

### Batches and slices

A batch contains `BatchHeader` followed by slices. Stream transports put a header before it: its length as a varuint of at most four bytes. Batches are at most 64 MiB.

A slice contains frames for one `Route`: sender role, channel, and connection. The connection is `0` before establishment. The slice's varuint key selects its route:

| Key | Following data | Meaning |
|---|---|---|
| `0` | Full route | Unaliased route |
| `2a - 1` | Full route | Announce alias `a` |
| `2a` | Nothing | Use announced alias `a` |

A varuint slice length follows every slice except the final one, which ends with the batch.

Senders allocate the smallest available aliases, up to 8191; larger aliases are ignored. An alias may be reused only after the batch containing the old route's final frames. Aliases are sender-local and forgotten on disconnect.

### Frames and messages

A frame contains a one-byte `FrameKind`, a varuint payload length, and its payload. The final frame of a slice sets `0x80` on its kind and omits the length. Fragmented frames use `Fragment` payloads and are reassembled in route order.

Message bodies extend to the end of their payload and use the negotiated protocol minor. Exchange ids are varuints allocated by the message sender and scoped to its receiver. An exchange id remains allocated until its response settles. Exact frame payloads are declared in [`core/`](core/).

Core 2.0 adds `MessageItems` and `ResponseItems`. Each carries one exchange id, a nonzero two-byte little-endian item count, then that many items in order. Each item starts with its byte length as a varuint. Reject a zero count, truncated item or trailing bytes as a malformed frame. Each item consumes one credit, just as in `MessageItem` or `ResponseItem`.

Apply malformed or unknown input as follows:

- Drop slices with unknown routes or aliases.
- Stop at malformed slices or frames, preserving frames already read.
- Skip unknown frame kinds.
- Require the current connection for message frames. Control frames follow the connection rules below.

## Sending and limits

`send` uses ordered delivery. A prompt send follows the same admission and ordering rules and requests an earlier flush when connected. Repeated requests may share a flush. An immediate prompt flush serves ordered output before selecting snapshots. An earlier flush cannot bypass driver backpressure or a prior fragment.

The default ordered strategy uses the following batch and channel budgets. A custom [ordered strategy](README.md#custom-delivery-strategies) can change grouping, budgets and flush thresholds. The transport still enforces per-channel order, fragment continuity and capacity.

- Group frames written during one task into batches by bundle and route while preserving per-channel order. Flush a batch at 64 KiB.
- Give each channel a 64 KiB share divided by the channels waiting in its bundle. Always admit its first frame; complete it when it fits the larger of its share and 16 KiB.
- Fragment larger frames across batches. Later frames from that channel wait for the final fragment.
- Preserve bundle order by oldest frame and channel order by first pending write. Graceful channel closure flushes accepted batches in order before `Close`. Local closure does not confirm delivery. Keep the driver and its runtime running until transmission completes or the connection fails.
- Queue messages until connected. Drop a notification newer than the negotiated minor; fail a request newer than it as `UnsupportedVersion`.
- Fail or reject traffic above configured limits as `Overload`.
- Fail new writes when at least 16 MiB is awaiting transport transmission, counting the batches a driver has queued but not yet written. At this limit, a provider delays its response to an `Open`, messages queued before the connection stay queued in order, and credit, cancellations, and rejections are deferred. Until the `Ack` is sent or received, new messages join the queue, up to its limit. Afterwards, they fail as `Overload` until the queued messages and deferred frames are written. If the connection ends first, both are discarded. Add up the deferred credit of a stream, and discard it once the stream ends or is canceled or rejected.

Resume blocked writes on driver notifications. Use one shared 10 ms capacity check per transport while a notification is unavailable. Delivery flush and expiry deadlines still apply while output is blocked.

If another deferred rejection would exceed the channel's limit, close that channel with `Overload`. Rust and TypeScript use the incoming message limit. Both .NET roles allow 16,384 deferred rejections per channel. Also close the affected channel with `Overload` when a rejection, credit or cancellation cannot fit its frame limit. Retain the endpoint until the final `Close` can be written or the transport fails.

Delay unary request handlers when the transport is full and reads can continue. A value response, stream end, or declared failure from an already running handler waits in that active exchange until the transport can write again. Cancellation or disconnect releases waiting writers. Responses can complete in a different order than their requests; frames already submitted to a channel keep their order.

For large results use Rust `responder.respond_with(|| value).await`, return TypeScript `context.respondWith(() => value)` from the router, or return .NET `context.RespondWith(() => value)` from the handler. These operations check capacity before calling a synchronous builder. The builder must not write to the same transport. A value built before calling the responder already consumes memory; the number of such values is limited by active exchanges, not the transport byte limit. Stream credit and the limits on initiating new messages still apply.

### Delivery strategies

Register at most one instance of a strategy type per transport. Bind an outgoing `snapshot by` notification to one strategy for the current connection. Only explicit submissions use this binding. A strategy may reject a submission or request storage for one frame. A replacement must identify a live frame of the same binding and key. Each successful submission gives the strategy a new handle. Request storage with `submission.store(commit, previous?)` in TypeScript or `submission.Store(commit, previous)` in .NET. Omit `previous` for a new frame. The writer calls `commit(handle)` once, after the strategy returns and admission succeeds. If the strategy throws or admission fails, the writer skips the callback. Publish the handle and scheduling state together in the callback. The writer owns the bytes, accounts for all strategies together and releases bindings on disconnect. Pending strategy bytes must stay below 16 MiB. Growth must fit the remaining transport capacity after ordered output, driver bytes and outstanding reservations.

Rotate among ready strategies after each successful selection. A selection may commit up to 1,024 frames on one route within the planner's byte target. The first frame may exceed the target and use fragmentation. Give ordered output a turn before the next selection when both are ready. Strategy callbacks are synchronous. Selection ends the opportunity to replace an accepted frame; the existing transport completion rules apply to the resulting ordered output.

### Keyed snapshots

Snapshot delivery requires a notification declared `snapshot by field`, a registered policy and an explicit binding for the outgoing type on the current connection. The field is a required `u32` without a default. Its index participates in the protocol fingerprint. Refuse binding across migrated majors or before the negotiated minor includes the notification. When submitting a snapshot, read the key from the message and use the negotiated encoding. The peer and any relay receive ordinary frames. Ordinary sends of the same type remain ordered.

- A pending value belongs to one connection generation, notification type and unsigned 32-bit application key. `Stored` creates a slot. `Replaced` updates its value and expiry while retaining its position and flush eligibility. A failed submission leaves the preceding unexpired value intact.
- In TypeScript and .NET, selection and expiry callbacks can call the snapshot strategy again. Skip a slot while its callback runs. Apply the result only if the slot still contains the same handle. Skip removed slots and leave new slots for a later pass.
- Limit keys, encoded bytes and individual frame size per type and across the transport. Charge pending bytes against the 16 MiB threshold. A replacement can reuse its old charge. Only growth requires additional capacity.
- A manual flush marks the channel's current keys eligible. With an interval, the first new key starts the timer for its binding. The timer marks all current keys eligible once, even if several intervals elapsed. Expire uncommitted values at their maximum age, including while output is blocked.
- Select eligible values when writable, after prior ordered output on their route. At the first selection attempt, record how much ordered output precedes the update. Later writes cannot extend that wait. Finish any fragment in progress. After a snapshot batch, give ordered traffic another turn before selecting more snapshots. Committed frames retain their order through the final fragment. Subsequent submissions for that key create a new slot. A replacement keeps the original slot's position, so it can arrive before an event sent between the two submissions. Invalidate the key before sending any event that depends on its value or removes the entity. Use separate channels for independently paced traffic.
- Release uncommitted slots and bindings on disconnect. Rust and TypeScript drains include eligible values and exclude those awaiting a flush. A commit counts admission to ordered output; it does not confirm receipt.

### Default channel limits

| Limit | Default |
|---|---:|
| Queued messages | 2048 |
| Pending messages | 16384 |
| Incoming messages | 16384 |
| Actively responding messages | 8192 |

Message frames default to a 64 MiB limit unless channel options or the transport flavour specify one. Control frames are exempt. This core `max_message` limit is distinct from the definition's default 64 KiB limit on client-sent message frames described in [`docs/protocols.md`](../../docs/protocols.md#requirements-and-limits).

## Security

Secure transports use `Noise_XX_25519_ChaChaPoly_SHA256` (Noise revision 34), prologue `duplex`, and the core major. Handshake messages are slice-free batches. Static and ephemeral keys must be fresh and cryptographically random.

Identity payloads may contain an Ed25519 public key and a signature of `duplex identity` plus the handshake hash. Reject invalid, missing, or untrusted identities and mismatched batch-signing policy.

After the handshake:

- Keep `BatchHeader` clear and authenticate it as associated data.
- Encrypt the remainder with the handshake cipher and a per-batch counter nonce.
- When required, append an Ed25519 signature of `duplex batch` plus the batch.
- On handshake, decryption, or verification failure, close all channels as `Insecure` and send nothing more.

Peers with different core majors cannot complete a secure handshake. If a handshake message fails and its batch header has another core major, close all channels as `VersionMismatch` instead. That header is not authenticated, so it selects only the reason and never lets a connection continue.

Protocols may require encryption, authenticated identities, or signed batches. Channels needing unavailable security close as `Insecure` before sending application data.

## Versions and connections

### Negotiation

A client sends its core and protocol versions and protocol fingerprint in `Open`. A provider serves its major and older majors reachable through migrations.

- Refuse incompatible majors or fingerprints as `VersionMismatch`, and unsupported minors as `UnsupportedVersion`.
- A refused client reports the provider's version and majors from the `Refuse` frame, and which side is older, so its user knows whether to update the provider or the client.
- Read an `Open` in the layout of the core major in its batch header. Core 1 encodes the fingerprint after the two versions; core 2 encodes it before them. `Listen` and `Refuse` have the same layout in both.
- A client without a connection closes as `VersionMismatch` when a `Listen` has another core major, because that provider may be unable to read its `Open`. Only the provider's core major is then known, so the client reports minor 0 and no protocol majors.
- `Ack` selects the client's major and the older minor, includes its fingerprint, and reports deprecation.
- Clients reject an `Ack` they cannot speak as `VersionMismatch`.
- Providers migrate older-major traffic up on receipt and down on send.
- A protocol without a handshake accepts every client. Otherwise, the connect handler supplies the acceptance or denial payload.

### Lifetime

The client sends `Open`, retries it during the handshake, and queues application messages until `Ack`. The provider sends `Listen` and permits one pending acceptance. While deciding or waiting to commit its reply, the provider ignores repeats of the same Open ID, even if their version fields differ. A different compatible `Open` cannot replace a pending acceptance. A provider activates the session only once its `Ack` commits to ordered output. On an active connection a compatible repeat receives the existing `Ack`; another client's compatible `Open` receives `Busy`.

In Rust and TypeScript a blocked `Open`, `Listen` or `Refuse` waits for a writer turn even with health checks disabled. Repeated attempts share one pending control per endpoint. Drain includes that control until transmission, a handshake transition that supersedes it, or channel closure.

Connection ids come from driver randomness. Providers hash four little-endian u32 words with `hash = (hash + word) × 0x93d765dd mod 2³²`, rotate left 15 bits, and replace zero with 1.

`Close` ends the current connection with its reason. A matching `Close` blocks new traffic immediately. Dispatch earlier complete notifications and response settlements in order before publishing the close event. Invoking a notification handler suffices; its asynchronous work can continue. Cancel unstarted requests and discard incomplete fragments. A provider processes a subsequent `Open` after the old connection ends; traffic before the new acknowledgement is invalid. Driver disconnection closes locally without notifying the peer.

### Health checks

Health checks use these implemented defaults unless configured otherwise:

| Setting | Default |
|---|---:|
| `interval` | 5s |
| `unhealthy_threshold` | 2 |
| `close_threshold` | 3 |

Both peers run the following algorithm at `interval` while connected:

1. Treat anything received from the remote on the connection, including messages, `Ping`, and `Pong`, as activity. Activity resets the missed-check count to zero and marks activity since the previous check.
2. If a check finds activity since the previous check, clear that mark. Do not increment the missed-check count and do not send a `Ping`.
3. Otherwise, increment the missed-check count by one.
4. If the count is at most `close_threshold`, send a `Ping`. Every peer answers a `Ping` with a `Pong`.
5. A count greater than `unhealthy_threshold` marks the connection unhealthy. Hooks observe health changes.
6. A count greater than `close_threshold` closes the connection as `Timeout` instead of sending another `Ping`.

Both peers must check alike. Configure health checks in the definition's flavours rather than in only one peer's channel options: a peer without health checks never pings, and the other peer closes the connection after more than `close_threshold` consecutive checks without activity.

## Messages and streams

- Responses may be single values or streams. Declared failures produce `failed`; protocol rejections produce `rejected`.
- Closing fails pending responses and streams as `closed` and rejects new sends.
- A stream item belongs to the exchange that started the write. If the exchange ends or a matching `Close` arrives during iteration or encoding, discard the uncommitted item and fail the write. Reusing the connection or exchange id cannot make the write valid again.
- A response has at most one final frame: `ResponseEnd` or `Failure`. Once that frame is committed, a cancellation during submission cannot produce a second one.
- Streams are credit-based. Initial credit is one item; receivers grant the remaining window at stream start and refill it when outstanding credit falls to half the window.
- Window size is bounded by 1 MiB divided by the maximum item size and by channel, protocol-flavour, or driver configuration. Defaults are 16384 for HTTP and 4096 otherwise. Existing grants remain valid if the window shrinks.
- Cancellation removes an unsent request from the queue. For a committed request, fail the caller locally and send `Cancel`. Retain the id until the final reply arrives or the session ends. The receiver stops a live request, even before dispatch, and rejects it once with `Cancellation`. Ignore `Cancel` once the final response frame is committed.
- The final reply retires any unsent `Cancel` and response credit for that exchange, even when earlier notifications delay delivery of the reply. A request cancelled during the initial credit grant never enters its handler.
- Providers validate client messages, streams, and responses against declared types, requirements, limits, and item counts. Invalid requests are rejected with `Invalid` and a `Violation`; invalid notifications are dropped. Senders validate unless disabled; clients do not validate provider traffic.
- An `Invalid` rejection always carries a `Violation`. If a handler or codec supplies `Invalid` without an encodable violation, send `HandlerFailure` instead. A violation that exceeds the channel's frame limit follows the `Overload` rule above.
- Timeouts come from the message definition or transport flavour. Measure from arrival or the latest stream activity. Each stream item counts separately, including in a bulk send. Reaching the end of an iterator does not count as activity. Receivers reject timed-out requests as `Timeout`; senders cancel their own.
- Pause the handler timeout only while a response write waits for credit. Resume the unused interval when credit arrives or the wait is cancelled. A zero grant does not end the wait. Stream activity starts a fresh interval, even if the timer is paused. Time spent waiting for transport capacity counts toward the timeout.
- Unsupported versions, malformed segments, duplicate pending ids, oversized traffic, and responses for ended connections are rejected, cancelled, or dropped according to their frame direction and the scenarios.
- Check the route and pending exchange id before refusing oversized traffic. Ignore duplicate requests while the original is pending. An oversized `ResponseEnd` or `Failure` settles the exchange as `Overload`; an oversized `ResponseStart` or `ResponseItem` cancels the still-open response stream.
