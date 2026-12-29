# Duplex flow control

When the destination is full, the producer waits or the operation fails with `Overload`. A relay pauses its source. Refused writes leave no retry queue. Only committed bytes enter ordered output and pass through relays.

[SPEC.md](../libs/duplex/SPEC.md) defines the runtime rules. For setup and examples see [Rust](../libs/duplex/README.md#rust), [TypeScript](../libs/duplex/ts/README.md) and [.NET](../libs/duplex/dotnet/README.md).

## Write capacity

One transport shares a **16 MiB admission threshold** across channels. Count ordered bytes, unwritten driver bytes and encoded values pending in delivery strategies once each. Selection transfers the charge from strategy storage to ordered output; submission transfers it to the driver.

| Operation | Capacity check |
|---|---|
| Ordered frame | Check the total **before** encoding. A valid frame can cross the threshold. On encoding or size failure discard only the unfinished frame. |
| Keyed submission | Charge only growth. It must fit the remaining space after reservations and leave strategy storage strictly below 16 MiB. A smaller replacement can proceed while writers wait. |
| Relay batch | Check the entire source batch before forwarding any slice. If both ordered and driver bytes are zero, admit one batch even with pending strategy data. Driver limits still apply. |

Each waiting endpoint gets one admission per turn, including deferred response builders. A direct send that would bypass another writer can fail with `Overload` even after space opens. A relay can reserve space for its next batch unless strategy data alone prevents it from fitting. Drivers signal capacity when possible; otherwise the transport shares one 10 ms check across waiters. Flush and expiry timers continue while blocked.

### What waits

- **Handshake:** retain one provider decision until `Ack` commits. Install the session before a flush can cause a synchronous reply. Messages queued before `Ack` keep their order; new sends after `Ack` wait behind deferred controls and queued traffic or fail with `Overload`.
- **Protocol controls:** combine credit per stream and direction. Retire obsolete credit and cancellation on terminal input. Deferred rejections are bounded by the incoming limit in Rust and TypeScript and by 16,384 per channel in .NET. Exceeding that bound or the frame limit for a rejection, credit or cancellation closes the channel with `Overload`.
- **Requests:** delay unstarted unary handlers. Each running exchange can retain one result or builder. For large values use `respond_with`, `respondWith` or `RespondWith`. Build synchronously after capacity becomes available. Writing to the same transport inside the builder is invalid.
- **Streams:** a write needs both item credit and transport space. The first grant is one item. The receiver grants the rest at startup and replenishes at half the window as it consumes items. The default is 4,096 items (HTTP: 16,384), capped by 1 MiB divided by the maximum item size. Existing grants survive a smaller window. Response credit waits suspend the activity timeout.

### Batching and completion

The [ordered planner](../libs/duplex/SPEC.md#sending-and-limits) divides 64 KiB among waiting channels in a bundle. It admits the first frame and completes it if it fits the larger of the channel share and 16 KiB. Larger frames continue in fragments before later frames on that route. An interrupted pass resumes at the next bundle. Prompt sends request an earlier ordered flush.

Submit one record at a time, including handshake records. Account for security overhead when checking available space and the driver's maximum. A temporary shortage leaves committed bytes in ordered output. A failed submission ends the transport. Never replay a submitted record.

| [Driver result](../libs/duplex/SPEC.md#driver-completion) | Action |
|---|---|
| `Complete` | The tracked write finished synchronously. |
| `Pending` | After returning, complete the local sequence once or disconnect. A writable signal only reports capacity. |
| `Untracked` | The driver took ownership. HTTP and browser WebSockets use this mode. |

Ignore stale and duplicate completions. A matching completion inside submission, a mode mismatch or sequence exhaustion ends the transport with `ConnectionLoss`. A disconnect during submission keeps its original reason.

In Rust and TypeScript, `drain` requires tracked completion. Keep the runtime running through deferred output, eligible snapshots and final relay writes. Pending handlers and snapshots awaiting a flush fall outside the wait. Cancelling a drain releases only that waiter. Success confirms local transmission; applications that need proof of processing must request a response.

## Relays

Rust and TypeScript allow one batch per direction. Acknowledge it after the driver completes the last record carrying its bytes. Later unrelated records can finish independently. Preserve fragment boundaries and flags across hops.

While waiting for a port receipt, pause the shared reader. This delays every channel on that transport. A second batch for the same relay from a driver unable to pause closes that relay with `Overload`. Release the pause on receipt or disconnect. Use independent forwarding loops and deadlines for [port bridges](../libs/duplex/README.md#relay-ports-and-writer-completion).

On graceful shutdown, finish the admitted batch and send `Close` if the connection is still active. Keep the endpoint registered until completion or transport failure.

## HTTP receive cursor

Across all runtimes, the client acknowledges the last **contiguous** downstream sequence. After clean EOF on an `http_stream` or `sse` GET, reopen with the same transport ID **only if the cursor advanced during that response**. Otherwise report clean EOF. Heartbeats and duplicates leave the cursor unchanged. Empty long polls can continue.

Serialize POSTs. If a POST's outcome is unknown, never repeat it on that connection. Only the peer cursor frees retained records; local handoff reduces outstanding bytes. Bound both counts and retain only accepted records. See [HTTP framing and headers](../libs/duplex/SPEC.md#http-transport).

## Input and dispatch

Read the complete batch before invoking handlers. Apply control, credit and cancellation immediately. Dispatch in arrival order, yielding after 1,024 messages or 1 ms. A fragmented notification reserves its position at its first fragment across all channels. Earlier notifications run before later replies reach callers; asynchronous handlers can finish later.

| Limit | At capacity |
|---|---|
| Ready work per transport | Pause reads above 4,096 messages and resume below 1,024. Exclude work behind an incomplete fragment. |
| Incoming messages per channel | Count requests and notifications through dispatch, even after cancellation or behind fragments. Reject excess requests and close on excess notifications with `Overload`. |
| Runnable input buffers in .NET | Count each buffer once. Pause above 1 MiB, resume below 256 KiB. Exclude work waiting for fragments or write capacity. |

If message count pauses reads and output is full, reject unstarted unary requests at the front with `Overload` until either condition clears. Byte pressure alone only pauses reads. See [default channel limits](../libs/duplex/SPEC.md#default-channel-limits).

## Cancellation and close

Cancel a queued request by removing it. After commit, cancel locally, send `Cancel` and reserve the exchange ID until the terminal reply or session end. Ignore cancellation after the final response commits, even during submission. Recheck session and exchange identity after callbacks: the same numeric IDs can already belong to a new connection.

A matching `Close` blocks new traffic, cancels unstarted requests and discards incomplete fragments. Dispatch earlier complete notifications and replies before publishing the end. Clear the old session's state before callbacks can queue new work. A provider can then listen again. Clean EOF between records preserves these deliveries for channels with a matching `Close`; a partial record, I/O error or abort can interrupt them.

## Strategy contract

Each transport uses one [ordered strategy](../libs/duplex/README.md#custom-delivery-strategies) to choose flush thresholds, group routes and divide the byte budget. The default is `BatchStrategy`. The transport owns committed frames, preserves order through fragmentation and enforces capacity.

Explicit [keyed submissions](../libs/duplex/README.md#delivery) use a separate delivery strategy. Implement the [Rust](../libs/duplex/rs/duplex-strategy/src/delivery/policy.rs), [TypeScript](../libs/duplex/ts/duplex-strategy/src/delivery/strategy.ts) or [.NET](../libs/duplex/dotnet/duplex-strategy/src/Delivery/IDeliveryStrategy.cs) contract:

1. **Bind** once per outgoing type and connection. Return the largest acceptable encoded frame.
2. **Submit** one frame or refuse it. A replacement must identify a live handle for the same binding and key. In Rust publish the new handle after storage succeeds. In TypeScript and .NET use `submission.store(commit, previous?)` or `submission.Store(commit, previous)`; omit `previous` for insertion. Publish the handle, readiness and deadline together in the successful commit callback.
3. **Schedule** eligible handles and report the next absolute deadline. Release expired handles even when output is full. An unchanged overdue deadline needs selection progress to run again.
4. **Select** in priority order. Remove `Accepted` handles, retain and skip `Blocked` ones, stop at `Full`. A turn selects up to 1,024 frames on one route. Rotate ready strategies after success and give ordered traffic a turn between selections.
5. **Invalidate** by returning the matching handle. On disconnect release every handle of that binding.

The writer owns the bytes. Keep callbacks synchronous, use them only during the call and avoid re-entering the transport. See [delivery strategy rules](../libs/duplex/SPEC.md#delivery-strategies).
