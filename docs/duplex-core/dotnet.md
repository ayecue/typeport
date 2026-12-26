# .NET Duplex Core: a provider composed around a session and a hub

Design proposal against `35e8816` · [TypeScript](typescript.md) · [Rust](rust.md) · [Current layout](../duplex-flow-control.md#core-layout) · [Roles and scope](../../libs/duplex/dotnet/README.md#roles-and-scope)

**Implementation:** [ProviderChannel](../../libs/duplex/dotnet/duplex-provider/src/Channel.cs) delegates negotiation to [OpenAcceptance](../../libs/duplex/dotnet/duplex-provider/src/Handshake/Acceptance.cs), session teardown to [ChannelLifecycle](../../libs/duplex/dotnet/duplex-channel/src/Connection/Lifecycle.cs) and notification writes to [NotificationSender](../../libs/duplex/dotnet/duplex-channel/src/Output/Sender.cs). The restructuring preceded the fixes for acceptance, session teardown and rejection limits. The rollout below records the original proposal. Historical source links point to `35e8816`; use `git show 35e8816:<path>` locally.

**Decision:** keep `ProviderChannel` as the generated base class, `Transport` as the driver-facing connection and `Hub` as the public scheduling API. Internally, give an accepted session an identity, put channel work behind that identity, and make the hub the only scheduler of provider state. Use sealed collaborators, immutable values for descriptors and explicit interfaces at extension boundaries. No new public runtime dependency is needed for this split.

**First extraction:** split protocol descriptors and frame value types. Use the resulting contracts to test the hub against a fake `IScheduledTransport` before changing the provider. Keep all existing assemblies and source packages. Verify the generated provider consuming each form after each move.

**Baseline:** the core project passed 118 tests. Separate probes reproduced [a generator mismatch and three provider lifecycle defects](#decisions-to-isolate-from-restructuring). The [source-package probe](#extensibility-packages-and-rollout) confirmed that two contextual `Sender.cs` paths survive installation. Keep those checks independent: the existing suite can pass with a broken generated consumer.

All source paths are relative to [`libs/duplex/dotnet/duplex-core/src`](https://github.com/ayecue/typeport/tree/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src). Links and line numbers refer to the baseline. Paths in the maps are proposed. Keep up to five direct source files per folder, one handwritten class per file, contextual filenames and verb-led methods including getter methods. Preserve public properties, generated filenames, type names, constructors, event signatures and the public namespace `Typeport.Duplex`.

[Channel](#channel-decomposition) · [Scheduling and output](#hub-and-transport) · [Protocol](#protocol-and-frame-leaves) · [Rollout](#extensibility-packages-and-rollout) · [Separate fixes](#decisions-to-isolate-from-restructuring) · [Open questions](#open-questions)

## What this runtime needs

The [provider contract](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/README.md#provider-only-scope) covers notifications in both directions. A request is validated and rejected. There is no client exchange, response stream, credit protocol, message timeout, major migration, user handshake payload or worker relay to generalize. The transport security handshake is implemented and independent of the protocol's `Open`/`Ack`.

Three places need structural work:

- [`Channel/ProviderChannel.cs:41–90`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L41) mixes transport attachment, health, queued notifications, deferred rejection, session identity and fragments. The same file decides compatibility, dispatches user callbacks and implements an endpoint. Splitting it into `partial` files would retain every dependency.
- [`Transport/Transport.cs:51–84`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L51) owns security, driver output, aliases, scheduling, endpoint lookup, fragment ordering and delivery timers. Its `IDriver.Send(byte[])` returns `void`; `IQueuingDriver` adds a byte count. There is no completion receipt on which to base a drain promise.
- [`Transport/Hub.cs:9–39`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Hub.cs#L9) combines monitor-protected cross-thread state with hub-thread message cycles and flushes. Moving the monitor, timer list and next due time into different lock domains could lose a wakeup.

```mermaid
flowchart TD
  G[Generated TrackerChannel] --> P[ProviderChannel]
  P --> L[ProviderLifecycle]
  P --> N[NotificationSender]
  P --> O[DeliveryBinding]
  L --> S[ActiveSession]
  L --> H[HealthMonitor]
  L --> C[ControlWriter]
  T[Transport] --> R[BatchRouter]
  R --> E[ProviderEndpoint]
  E --> SR[SliceReceiver]
  SR --> F[FrameDispatcher]
  F --> L
  F --> W[Transport work order]
  W --> K[NotificationDispatch]
  W --> Q[RequestValidation]
  K --> V[BodyReader]
  Q --> V
  K --> A[Router.Notify]
  Q --> J[Request rejection]
  N --> B[FrameOutput]
  C --> B
  O --> Z[TransportWriter]
  J --> B
  B --> Z
  Z --> D[DeliveryRegistry]
  Z --> X[Egress]
  Z --> Y[BatchSender]
  Y --> I[IDriver]
  U[Hub] --> Tgt[IScheduledTransport]
  Tgt --> W
  Tgt --> Z
```

Arrows describe collaboration. The hub selects **when** a transport can run, the transport orders channel work, and the session determines whether the work is still valid. The driver posts socket work to the hub. Direct calls such as `Receive`, `Send` and `Close` execute synchronously on the caller's thread. Require callers to respect hub affinity; the public methods do not marshal themselves.

## Channel decomposition

```text
Channel/
  Provider.cs  Options.cs  Settings.cs  Endpoint.cs
  Connection/{Lifecycle,Active,Session,Health,Monitor}.cs
    Handshake/{Negotiation,Acceptance,Identity}.cs
  Input/{Receiver,Dispatcher,Fragments,Limits}.cs
  Dispatch/{Notifications,Requests,Body}.cs
  Output/{Frames,Controls,Sender,Pending,Capacity}.cs
    Rejections/{Writer,Queue,Entry}.cs
    Delivery/{Binding,Encoding}.cs
```

`Channel/Provider.cs` defines `ProviderChannel`. `Connection/Active.cs` defines the public `ActiveConnection` event value. `Connection/Session.cs` defines the internal `ActiveSession` reference. `Connection/Monitor.cs` owns `HealthMonitor`.

**Assign namespaces by visibility first.** Every public type keeps `Typeport.Duplex`, wherever its file moves. Compare the public API by fully qualified name, including `Health`, `ActiveConnection`, `ChannelOptions`, protocol descriptors, codecs, generated-code attributes, exceptions, [driver interfaces](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L8) and [both security interfaces](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/TransportSecurity.cs#L4). Keep [generated declarations](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Definition.g.cs#L7) in place.

Internal types under `Channel/` use `Typeport.Duplex.Internal.Provider`. The other internal namespaces are `.Internal.Scheduler` for `Scheduling/`, `.Internal.Network` for `Transport/`, `.Internal.Frames` for `Frames/` and `.Internal.Protocol` for `Protocol/`, including `NotificationCatalog` and `EmptyRouter`. Source-package consumers compile these types into their assembly. A `using Typeport.Duplex;` should leave their own `Control` and `Frame` unambiguous. Avoid a namespace called `Transport` that could shadow the public type.

| Current source in [`ProviderChannel.cs`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs) | Proposed type and state | Use and boundary |
|---|---|---|
| 11–40, 68–111, 964–986 | `ProviderChannel` keeps public properties/events, `Send`, delivery methods and protected constructor. `internal sealed class ProviderEndpoint : IEndpoint` owns attach/detach and dispatches transport callbacks. | Generated [TrackerChannel and TrackerRouter](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-test-support/src/Generated/Tracking.Provider.g.cs#L337) must compile unchanged. Validate core compatibility, resolve the flavour by driver name, construct collaborators, attach once, then `Hub.Post` start. Do not call overridable code in the base constructor. |
| 49–66, 282–364, 940–963 | `ProviderLifecycle` owns current session, listen/end/closed state and final reason. `ActiveSession` owns negotiated values, Open ID, cached Ack and pending request IDs. | A numeric connection can repeat. Pass the session object into scheduled work. `NotificationSender` lives for the provider's lifetime and owns the only `PendingNotifications` instance. `ProviderChannel` has no queue field. |
| 113–148, 364–403 | `HealthMonitor` owns missed count, activity, last reported health and interval registration. `Health` remains the public enum. | Valid traffic and Ping/Pong share `RecordActivity`. `RunHealthCheck` and the scheduled callback call the same method. Timeout ends the session and relistens. Dispose the interval at channel close; reset checks on listen and acceptance. |
| 404–487, 567–586 | `VersionNegotiation` checks core major, protocol major, fingerprint, unsupported minor, deprecation and lower minor. `ConnectionIdentity` derives the nonzero ID. `OpenAcceptance` matches duplicate attempts and owns a pending valid Open. | Evaluate compatibility before duplicate handling. For the active Open ID, replay the cached Ack; refuse another ID with `Busy`. Generate identity only when admission is available. The negotiation object has no hub or event subscriptions. |
| 149–233 | `NotificationCatalog` in `Protocol/Messages` reads a `ProtocolDefinition` and takes the **receiving** `Role` as input. `DeliveryBinding` checks the current session/type and delegates to `DeliveryEncoding`. | Normal and prompt sends, binding and offers validate outbound descriptors against `Role.Client`; inbound lookup uses `Role.Provider`. Offers additionally require `ISnapshotMessage`, declared eligibility and an available minor. Use the generated key accessor. Invalidation and flush retain their no-binding behavior. |
| 234–281, 488–541 | `NotificationSender` owns admission, `PendingNotifications` owns `(MessageType, byte[])` and `MaxQueue`. | Encode once before activation. With an older peer, decode and re-encode at the negotiated minor or skip an unavailable queued type. A full preconnection queue or a blocked connected send throws `ChannelException.CreateRejection(ErrorCode.Overload)`. A new connected send of an unavailable type throws `CreateUnavailable()`. `SendPrompt` requests an earlier flush only after a successful connected send. |
| 542–566 | `CapacityRetry` owns one disposable registration per channel. `OpenAcceptance` owns the pending Open. | The first scheduled action wins. Distinguish an acceptance wake from a send wake. Clear the registration **before** invoking its action so the action can reschedule. Preserve the `ChannelException` boundary. Cancel on completion, end and close. |
| 588–669, 924–939 | `FrameOutput` centralizes route and encoder transaction. `ControlWriter` uses the active core minor **at write time**, otherwise `BinaryWriter.NewestMinor`. `RejectionWriter` and `PendingRejections` use the active route and protocol minor. | Both Close after clearing `active` and Listen use the fallback. Drain older rejections first, then try the current rejection immediately if capacity allows. Only deferral uses the 16,384 limit. Rejections precede queued notifications. |
| 670–754, 840–923 | `SliceReceiver` reads frames. `FrameDispatcher` applies controls, route/role checks and activity. `FragmentReceiver` owns control/data assemblers. `FrameLimits` covers complete frames and reassembly refusal. | Re-evaluate the session minor per frame. Never touch the active assembler for a stale connection. Only an incomplete notification reserves a mark. |
| 755–839 | `NotificationDispatch`, `RequestValidation` and `BodyReader` | Both directions of inbound handling share body limits, validated decode, conversion of validation exceptions and `VerifyEnd`. Notification failure drops the notification; request failure has a wire reason. Only notifications reach `Router.Notify`. |

Under `Channel/Output/`, `Frames.cs` defines `FrameOutput`, `Controls.cs` defines `ControlWriter`, `Sender.cs` defines `NotificationSender`, `Pending.cs` defines `PendingNotifications` and `Capacity.cs` defines `CapacityRetry`. `Rejections/{Writer,Queue,Entry}.cs` define `RejectionWriter`, its `PendingRejections` store and the `Rejection` value. A rejection carries no session identity. Retire that store's contents with the session.

`Delivery/Encoding.cs` defines the stateless `DeliveryEncoding`. It takes the validated message, descriptor, codec, negotiated minor and smaller of the binding and message limits. It [encodes a bounded frame](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L179) without access to the transport or pending storage. `DeliveryBinding` reads the generated key, checks the session again after user code and submits the offer. Only the transport decides whether replacing an existing value fits.

### Construction and reuse

1. Construct the catalog, settings, `FrameOutput`, `CapacityRetry`, `ControlWriter`, `RejectionWriter` and `NotificationSender` before the lifecycle. Give each output operation its current route or session explicitly. `FrameOutput` needs only the provider role, channel ID and writer operations. An output object never queries a partly constructed provider.
2. `ProviderLifecycle` creates `OpenAcceptance`, owns `HealthMonitor` and holds the output operations. It alone installs and retires the session. It supplies a read-only session view to `FrameDispatcher` and `DeliveryBinding`. A public `Send` passes the current session to `NotificationSender`; activation and a retry call the same `SendPending` operation. It drains rejections, then queued notifications. A full transport stops the producer or throws `Overload`. Adding a retry delegate list would let overload accumulate work.
3. Keep the public C# event declarations on `ProviderChannel`. Pass bound methods such as `RaiseEnd(ErrorCode)` to the lifecycle. Each method reads the event **at invocation**, so later subscriptions work. `ProviderLifecycle` alone decides when to invoke each callback. `EndSession` performs teardown; `EndAndListen` then checks the original attempt is still current before calling `Listen`. Final `Close` calls only `EndSession` before final cleanup.
4. `ProviderEndpoint` connects the receiver, handles physical disconnect and owns the detach action. Create it with the ready receiver and lifecycle. Pass its `Detach` method to the lifecycle when attaching, before posting start. Repeated sessions share one attachment and health interval. Closing before the start task runs must still detach exactly once.

`ChannelSettings` resolves configuration once. Preserve [the precedence rules](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ChannelOptions.cs#L26): explicit disable wins, explicit health settings can override a disabled flavour, and an absent override inherits the flavour or library default. Keep the client's wire-facing descriptor and the local codec choice independent.

The [single 10 ms retry slot](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L542) can exist before activation. Preserve first-action-wins scheduling during extraction. Clear the registration before calling the owning operation. A pending Open that never reached identity generation can repeat negotiation. A prepared candidate resumes at Ack admission with the same identity. Send retries resume the same `SendPending` path used by `OnAck` preparation. Neither path queues a refused application write. This provider has no Rust-style waiting writer grants. Adding endpoint rotation would require a separate fairness design.

### Three calls through a generated provider

Use the [calculator catalog and router](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-test-support/src/Generated/Calculator.Provider.g.cs#L695) to test the division. The two sides of the descriptor have different index spaces. Selecting a type by numeric ID alone can find a valid descriptor on the wrong side.

| Call | Route through the proposed objects | Where the path ends |
|---|---|---|
| `CalculatorChannel.Send(Progress)` | `ProviderChannel` → `NotificationCatalog` for `Role.Client` → `NotificationSender`. If listening, encode the local body and charge `PendingNotifications`. Otherwise drain earlier output and write at the negotiated minor. | `FrameOutput` borrows the encoder for one call. `TransportWriter` schedules a flush. `SendPrompt` uses the same path and requests the earlier flush only after success. |
| Peer sends `Log` | `BatchRouter` → `ProviderEndpoint` → `SliceReceiver` → `FrameDispatcher`. Capture the active session, descriptor for `Role.Provider` and bounded reader. Insert the notification at its mark, if any. | `NotificationDispatch` checks the session and minor when the hub runs the work. `BodyReader` validates and consumes the entire body. Only then does `CalculatorRouter.Notify` call `HandleLog`. |
| Peer sends `Add` | Same receiver. For a known request, claim its ID on the captured session. Schedule `RequestValidation` on the same transport order as `Log`. | After checking the session, remove the ID, check the minor and call `BodyReader`. `RejectionWriter` reports the precise failure or `UnhandledMessage` on valid input. Unknown requests bypass body work and [reject during parsing](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L740). |

Keep the dispatch objects per channel. Each operation takes its captured session, descriptor and reader as arguments. The object cannot store a “current message”: a nested `Receive` or a second queued task would overwrite it. Reuse the current `Action` scheduling contract until measurement justifies changing it.

### A session is the unit of cancellation

The existing [request check](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L784) checks `active != session` **before** removing an ID. Preserve that order. Make it hard to get wrong: `ActiveSession` is a sealed reference type without value equality. `RequestValidation` captures the admitted session and asks the current-session view `IsCurrent(session)` before touching the captured set. No code guesses validity from equality of two `uint` values. On retirement clear the captured set and release its delivery bindings. Queue entries for stale sessions become inert when the hub visits them.

For example, A accepts request 7; a Close ends A; B accepts request 7 on the same connection number; the queued action for A runs. It must leave B's set untouched. B's action can now reject **exactly once**. Use the same rule for scheduled notifications, nested offer encoding and a capacity callback that fires after a new session starts. The [existing regression](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L704) exercises request ID reuse.

### Lifecycle and control sequencing

| Trigger | Observable sequence at `35e8816` to characterize before moving ownership |
|---|---|
| Posted start | If already closed, return. Validate protocol security requirements and transport end reason; start the interval only for a valid channel. Reset health and send Listen on connection zero. |
| Valid Open, capacity unavailable | Keep one pending acceptance. Existing and new preconnection notifications stay in order up to the configured limit. After version checks, another valid Open, even with a different ID, is ignored while acceptance waits. `Busy` applies to an active session. |
| Valid Open, capacity available | Compute the negotiated values, prepare Ack, install the session, attempt Ack, drain older output, then publish `OnAck`. There is currently no further session check between the drain and `OnAck`. |
| Data and control in a batch | `OnAck`, `OnEnd` and `OnHealth` can run synchronously inside parsing. Queue notification and known request body work with the captured session. The outermost `Hub.EndReceive()` can run a cycle before `Receive` returns. A Close during parsing can invalidate earlier queued work. |
| Session end and relisten | Clear active identity and cached Ack, optionally write Close for the old connection, cancel retry, clear queued output, release route, publish `OnEnd` for an established session, clear assemblers/mark and request state, then unconditionally call `Listen()`. See the reentrant-close probe below. |
| Final close | Record terminal reason once, apply session teardown, flush accepted output, dispose health timer, detach once, then raise `OnClose`. Disconnect and insecure transport failure do not schedule a new Listen. |

The ordering in [Close and EndConnection](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L313) matters. `EndSession` captures the retiring session, cancels `CapacityRetry`, clears **both** `PendingNotifications` and `PendingRejections`, then releases the outgoing route before invoking `OnEnd`. A callback may queue a notification for the next session. After the callback, clear only the retired session's fragment state, mark and pending request IDs. Do not clear the sender a second time. Exercise both a subscriber sending from `OnAck` and one entering a new `Receive` in `OnEnd`. Isolate any behavior change and establish a new baseline first.

### Explicit failure policy

| Input | Existing result to preserve and test |
|---|---|
| Unknown notification, unavailable minor, malformed or invalid body | Discard without calling the router. A `ChannelException` from a notification handler does not kill the hub. Avoid broad exception catches that hide application errors. |
| Duplicate pending request, including an oversized duplicate | Leave the original request in the set. Do not send a second rejection. |
| Unknown type or type with no response used as a request | `UnhandledMessage`. For a known request, check minor before decoding, enforce body size and validation, map malformed input, otherwise reject `UnhandledMessage`. |
| Outbound message of the wrong protocol/direction, or a request supplied to `Send` | Reject at descriptor validation. The descriptor instance and index must match the generated catalog; name equality is insufficient. |
| Nested offer changes the session or replaces the old frame | Recheck after encoding and when committing the candidate. Keep the prior valid frame on failed admission. No callback may mutate storage after its owning operation returns. |

## Hub and transport

```text
Scheduling/{Hub,Mailbox,Timers,Registration,Runner}.cs
  Dispatch/{Cycle,Flush,IScheduledTransport}.cs
Driver/{IDriver,IQueuingDriver}.cs
Transport/
  Endpoints.cs  IEndpoint.cs  ScheduleTarget.cs
  Input/{BatchRouter,Slice,Aliases}.cs
  Dispatch/{Queue,Order,Entry,Mark}.cs
  Security/{ITransportSecurity,ISecureSession,Session}.cs
  Output/{Writer,Capacity,Flush,Sender}.cs
    Batching/{Egress,Outbox,Aliases,Encoding}.cs
    Delivery/{Registry,Storage,Candidate,Selection,Clock}.cs
      Data/{Binding,Pending}.cs
```

`src/Transport.cs` is the public façade. `Scheduling/Hub.cs` retains the public `Hub`. `Transport/Output/Delivery/Data/Pending.cs` defines `PendingDelivery`. The two `Sender.cs` files define `NotificationSender` and `BatchSender`. `TransportWriter` in `Transport/Output/Writer.cs` owns the sequence of operations across `TransportCapacity`, `Egress`, delivery selection and `FlushSchedule`. It exposes frame transactions to `FrameOutput` and bounded offers to `DeliveryBinding`. Neither caller can select another route for delivery, modify the alias tables or submit a record to the driver.

`Input/Slice.cs` defines `InboundSlice`. The two `Aliases.cs` files define `InboundAliasTable` and `OutboundAliasTable` respectively. `Scheduling/Registration.cs` defines `TimerRegistration`, replacing the [nested `Hub.Timer`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Hub.cs#L272). `Schedule` and `ScheduleInterval` return the registration itself as `IDisposable`. No second registration or wrapper is needed.

### Split by synchronization domain

| Domain | Proposed ownership | Rules |
|---|---|---|
| Cross-thread `Post`, stop and timer changes | `HubMailbox` owns the monitor, ready tasks, stop signal and `TimerSchedule`; `TimerRegistration : IDisposable` calls back into that mailbox for removal. `HubRunner` owns thread start and invokes the mailbox wait operation. | Under the same monitor, check stop, posted tasks, **pending flushes** and the next due timer immediately before [waiting](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Hub.cs#L250). Pulse under that lock. Select the next action under the lock and invoke it after release. Preserve `Hub(Func<long>?)` and manual `RunReadyWork()`. |
| Due timer selection | `TimerSchedule` owns registrations and earliest deadline. It has **no lock**. Only `HubMailbox` calls its methods while holding the mailbox monitor. `TimerRegistration.Dispose()` returns to that same mailbox. | Recalculate after cancellation. Alternate posted tasks and due timers under that lock. Overdue intervals skip missed ticks, preserving the [health-check behavior](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Hub.cs#L289). Invoke selected tasks and timer callbacks after leaving the monitor. |
| Hub-thread message dispatch | `DispatchCycle` owns receive depth, scheduled/active flags and transport rotation. `FlushSet` owns transports needing a flush. | Defer user dispatch until the outermost `EndReceive`. Process at most 16 messages per transport turn and 1,024 or 1 ms per cycle. Re-enqueue in `finally` and preserve scheduled yields. Snapshot the flush set before calling output; callback-generated writes belong to a subsequent pass. |
| Per-transport work on the hub thread | `TransportWork` owns ready actions and one scheduled-turn flag. `FragmentOrder` owns marks and intervening work. | Put the reassembled notification at its original mark; removing a mark releases work only up to the next unresolved mark. Clear all work on physical end. This is input ordering, never a queue of rejected sends. |
| Socket threads | Existing `StreamDriver` owns I/O locks, outbound arrays, byte count and stream disposal. | The [reader](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-driver-stream/src/StreamDriver.cs#L234) posts back to the hub. `Send` can write directly or retain the array; the encoder must never mutate a submitted array. `QueuedBytes` counts the batch being written. No scheduler lock crosses into socket I/O. |

`IScheduledTransport` exposes `HandleWork(limit, deadline)`, `HasWork()`, `Flush()`, `IsIdle()` and `HasFlushRequest`. One sealed `ScheduleTarget` per transport delegates dispatch to `TransportWork` and output to `TransportWriter`. The hub uses the same target for work rotation and flushing. `FlushSet` checks `HasFlushRequest` in constant time and clears the flag on every target in the current turn before calling the first `Flush()`. A callback can therefore request a new turn even for a transport still due to flush in this one. Only the hub thread mutates `FlushSet`; cross-thread producers use `Post`. The mailbox can call `FlushSet.HasPending()` on the hub thread inside its pre-wait check without acquiring a second lock or invoking subscriber code.

`Scheduling/Dispatch/Flush.cs` contains `FlushSet`. `Transport/Output/Flush.cs` contains `FlushSchedule`, which requests a turn for one target. `Transport/Dispatch/Queue.cs` holds `TransportWork` and `Entry.cs` holds the value representing a mark or a task. Preserve the [guarantee that the first item can run](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L123) even at the cycle deadline. Clear or restore `isAwaitingTurn` in `finally` so a throwing subscriber cannot strand the remaining tasks.

Move the [transport-wide insertion cursor](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L306) into an explicit operation. `FragmentOrder` returns a `FragmentMark` to `FragmentReceiver` only for an [incomplete notification](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L882). Supply it to the reassembled notification's enqueue call. Remove the mark on completion or discard, including decode failure and end. Later work enqueued from an event callback must not inherit that insertion point. Test two outstanding marks from different channels sharing one transport. Complete the second first, then replace the first session. Use one position per mark and keep list storage until there is evidence that lookup is costly.

### Transport responsibilities

1. **Receive and security.** `TransportSession` wraps the optional `ITransportSecurity`/`ISecureSession`. Start the security handshake via `Hub.Post`; send replies directly. A successful [handshake-only receive](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L155) calls `FlushAll()` so waiting Listen or data can leave. Reject invalid secure input as `Insecure`. Preserve [the signing requirement for older generated bindings](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L181). `BatchRouter` reads slices, resolves inbound aliases, flips sender role and looks up `(channel, local role)`. `EndpointTable` removes a registration only if the endpoint still matches. Snapshot endpoints for close/disconnect callbacks.
2. **Admission and encoding.** `TransportCapacity` reads ordered bytes, pending strategy bytes and current `IQueuingDriver.QueuedBytes`; a plain driver contributes zero reported bytes. The 16 MiB check at [`Begin`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Egress.cs#L142) measures occupancy **before** an ordered frame. `CommitFrame` checks the frame limit, so one admitted frame can cross the occupancy threshold. Preserve that distinction from bounded offers. `FrameOutput` pairs a successful `Begin` with `try/finally { transport.Commit(); }`. `Egress` alone stores the start offset, resets validation/minor, and truncates incomplete or oversized output. Test a reentrant custom codec before sharing mutable encoder state.
3. **Batching.** `Egress` owns per-peer outboxes, ready membership and [the ordered turn after a successful delivery selection](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Egress.cs#L193). `Outbox` implements the strategy's frame view. `Egress` consults `IOrderedPlanner<SliceRoute>` directly; `BatchEncoding` writes the selected ranges and updates offsets. `OutboundAliasTable` controls reuse after the last batch. Reuse the in-place single-outbox path and the shared batch writer for other cases. This provider has no keyed bundle groups. Prompt flush serves ordered traffic; it cannot overtake the current fragment.
4. **Delivery.** `DeliveryRegistry` owns instance registration and bindings, keyed by route and descriptor. `DeliveryStorage` owns frame bytes, handles and charges. `OfferCandidate` performs preflight and final checks even after reentrant strategy code. `DeliverySelection` rotates live strategies with one route per selection, a byte target and at most 1,024 entries. Preserve the cumulative [per-key ordered boundary](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/DeliveryRegistry.cs#L281) and do not interrupt a fragment. `DeliveryClock` holds one earliest deadline, rechecks registry identity and advances expiry even with a stalled driver. Discard must remove the actual frame charge. A strategy has no transport or encoder access.
5. **Submission and close.** `BatchSender.SendHandshake` passes handshake records straight to `IDriver.Send`. `SendApplication` requires `CanSend()` and seals only when a secure session exists. `FlushSchedule` coalesces prompts and returns pending transports to the hub. Preserve [`IsIdle() = !CanSend() || egress.IsEmpty`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L90); otherwise the [hub can schedule flush forever](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Hub.cs#L214) before the handshake completes. Eligible keyed offers can schedule the transport independently through [`ScheduleDelivery`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L379). Neither `FlushAll()` nor `IDriver.Send` confirms peer delivery. Keep physical end distinct from `CloseAll`: retire timers, aliases, output and ordered input, then notify a copy of the endpoint list. [StreamDriver disposal](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-driver-stream/src/StreamDriver.cs#L279) stays with the driver.

## Protocol and frame leaves

```text
src/{Definition.g,Transport}.cs
Compatibility/{GeneratedCode_0_1Attribute,GeneratedCode_0_6Attribute,GeneratedCode_1_0Attribute}.cs
Errors/{ChannelException,ChannelExceptionKind}.cs
Protocol/{Definition,Flavour,HealthCheck,SecurityLevel}.cs
  Messages/{Message,Type,ISnapshotMessage,Catalog}.cs
  Version/{Number,Info}.cs
  Routing/{Router,Empty}.cs
  Codec/{IPayloadCodec,Binary}.cs
Frames/{Decoded,Head,Layout,Control}.cs
  Encoding/{Reader,Writer,Varuint}.cs
  Slices/{Route,Key,KeyKind}.cs
  Batch/{Reader,Writer,Slice}.cs
```

Split [Protocol.cs](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Protocol/Protocol.cs#L11) by type. Preserve `MessageType` overloads, tags, field metadata and construction delegates, and generated-code attributes. `Protocol/Routing/Empty.cs` defines `internal sealed class EmptyRouter : Router` with an internal constructor. Keep [`Router.None`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Protocol/Protocol.cs#L276) as the same public static readonly field initialized once with `new EmptyRouter()`. Keep public `Message`, `ISnapshotMessage` and `IPayloadCodec` available to source and assembly consumers. Split the seven declarations in [Batch.cs](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Frames/Batch.cs#L9) and the five in [Frame.cs](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Frames/Frame.cs#L10). Keep `SliceRoute`, `SliceKey`, `InboundSlice` and `FrameHead` value types. Use names such as `PendingDelivery` for the registry's stored frame to avoid colliding with `Frame` once both are top-level. Reuse one layout definition for head inspection and complete reads.

`Frames/Decoded.cs` contains `Frame`. Under `Frames/Encoding`, `Reader.cs` and `Writer.cs` contain `FrameReader` and `FrameEncoder`; under `Frames/Batch` the same leaf names contain `BatchReader` and `BatchWriter`. `Frames/Batch/Slice.cs` contains a `Slice` read by `BatchReader`. Only `BatchRouter` can turn that wire value into an `InboundSlice` for an endpoint. `Frames/Slices` describes route and alias keys, shared by reading, writing and delivery. Keep protocol descriptors independent of the framing types. `NotificationCatalog` uses descriptors and roles, `FrameDispatcher` uses route and head information, and `BodyReader` adapts `IPayloadCodec` only after admission. Neither `Hub` nor `Egress` imports the generated provider.

## Extensibility, packages and rollout

Use the existing public extensions: a generated `Router` subclass for notifications, an `IPayloadCodec` for message bodies, an `IDriver` or `IQueuingDriver`, optional `ITransportSecurity`, and `IDeliveryStrategy<TOptions>` for declared keyed notifications. Keep `IOrderedPlanner<SliceRoute>` an internal choice: the route is an internal wire type. A custom keyed policy can select opaque local handles and request expiry; it cannot select a request, set a route, or mutate committed bytes. Prove this from a non-friend application compiled against both forms of the package.

| Where the application makes a choice | What can be replaced | What the provider keeps |
|---|---|---|
| [`new Transport(hub, driver, security)`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L68) | One driver and optional security implementation per transport. Multiple generated providers can share them. | The transport owns its session, route table and byte budget. Replacing a driver in a test requires no generated provider changes. |
| [Generated channel construction](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L68) | A generated router subclass and a [codec selected through options](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ChannelOptions.cs#L20) per channel. | Descriptor identity, validation, negotiated minor and session checks remain with the channel. A codec shared across channels receives the reader or writer for each call and cannot assume one current session. |
| [Strategy registration](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L343) and [binding](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L158) | Register the policy on the transport; bind a declared notification for a live session. | Retiring one session releases its bindings. The registration and unrelated channels survive. Verify with two providers on the same transport. |

Keep `IScheduledTransport` and `IEndpoint` internal. Their purpose is to let the hub schedule work and the transport deliver slices without knowing the provider class. Neither interface should become a required implementation for an application using the source package.

Default to internal sealed types in the existing assembly. The [binary project](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Typeport.Duplex.Core.csproj#L3) targets `netstandard2.1` with friend assemblies. The [source project](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/sources/Typeport.Duplex.Core.Sources.csproj#L13) globs C# recursively and propagates source dependencies. Plugin consumers compile those files into their own assembly. A new assembly makes sense for an independently optional implementation, as with security. Publishing it would also require a `.Sources` project, transitive packaging, package records and both consumer builds. No new reflection, run-time type discovery, default interface implementations or dynamic code generation are needed.

For a concrete extension test, register an independent policy that admits one pending value per binding and rejects a second offer until the first is selected. Run it beside the snapshot policy on a different declared type. Verify that only its own live handle can be selected, a stale callback cannot discard anything, and disconnect releases both bindings. Drive this through [`RegisterStrategy`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L343) and [the generated provider's inherited delivery API](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L158). The entry points and constructors must suffice without reflection or a friend assembly. For the source package also inspect imports: a successful build alone cannot prove independence when implementation types are visible in the consumer's assembly.

**Packaging baseline checked at `35e8816`.** `dotnet pack libs/duplex/dotnet/duplex-core/sources/Typeport.Duplex.Core.Sources.csproj --no-restore` produced `Typeport.Duplex.Core.Sources.0.6.1.nupkg`. Stripping `contentFiles/cs/any/Typeport.Duplex.Core/` from archive paths yielded all 18 source files with identical relative paths and bytes, excluding `bin/` and `obj/`. In a disposable export, two distinct probe classes in `Channel/Output/Sender.cs` and `Transport/Output/Sender.cs` both survived packing. A `netstandard2.1` consumer restored the package from a local feed into a fresh cache and compiled references to both types and `Hub` with warnings as errors. Repeat on the real layout. This checks NuGet and Roslyn; Unity import and execution still need a separate run.

| Phase | Change and removal criterion | Checks |
|---|---|---|
| 0 | Freeze public signatures, generated consumers, events and failures below. Check recursive paths before changing the layout. | Separate the generator and lifecycle fixes from the moves. Record successful and failed Ack transitions, wire frames, and the final close reason. |
| 1 | Move protocol, version, attributes, errors, route and frame declarations. | Build generated tracking and calculator providers, fixture, import, tag and payload codec tests. Update imports in the [friend assemblies](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Typeport.Duplex.Core.csproj#L13), especially `duplex-test-support` frame and scenario helpers, with each internal move. Repack both forms and compile a consumer declaring its own `Frame` and `Control`. |
| 2 | Extract hub mailbox, timer registration and cycle in separate commits. Keep one monitor. | [SchedulingTests](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/SchedulingTests.cs#L98), fake clock, manual and background runs, concurrent Post/Stop and cancelled earliest timer. Add `should_preserve_timer_fairness` with perpetual work and `should_release_monitor_before_callback`. |
| 3 | Extract `FrameOutput`, `ControlWriter`, the single retry registration, rejection writer and notification sender against the existing lifecycle. | Byte-check Close and Listen after clearing the session, queued minor downgrade, first-action-wins retry and overload during rejection drain. |
| 4 | Move pending IDs to `ActiveSession`. Extract acceptance, negotiation, lifecycle and health against phase 3 output. | [Delayed Ack](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L547), another Open while blocked, old timer after relisten, timeout, reentrant event subscribers and final reason. |
| 5 | Extract receive, ordering, validation and the endpoint. | [Fragments](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/FragmentTests.cs#L11), [session reuse](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L704), same-batch Close, malformed known request, oversized duplicate, invalid notification, two simultaneous channel marks. |
| 6 | Isolate transport output, delivery and the security session. Keep one source of byte accounting. | [EgressTest](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/EgressTest.cs), [blocked expiry and ordering](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L318), saturation at limit ±1 byte, foreign and expired handles, nested offers, handshake-only flush and signed/plain Rust TCP client. |
| 7 | Remove temporary adapters. Confirm no channel class owns a transport dictionary or scheduler lock. | Run core, driver-stream and security test projects; workspace tests and clean package tests. Compare detached `35e8816` and trial Release replays, allocations, multi-client p99, throughput and stalled-reader memory. Verify Mono/IL2CPP in the target Unity environment separately. |

During implementation use `dotnet test --project libs/duplex/dotnet/duplex-core/tests/Typeport.Duplex.Core.Tests.csproj` for the focused suite. Run `make format`, `make lint`, `make test` and `make test-packages` using the [repository targets](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/Makefile#L21); run release checks on a prepared disposable export. There is no `make check` target. Use `should_` for new test methods under the supplied rule. The current [C# suite](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/FragmentTests.cs#L11) uses `Should_`; leave unrelated tests alone. Keep comments only for constraints that names cannot explain.

### Decisions to isolate from restructuring

- **Generated health checks — reproduced.** A temporary provider with `flavour stdio { health_check = { interval = 1000, close_threshold = 7 }; }` produced [`HealthCheck.Default.With(1000, null, 7)`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/rs/duplex-cs/src/declarations.rs#L176). Roslyn reported CS1061 against the built core. Changing only that call in the temporary output to [`ApplyOverrides`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Protocol/Protocol.cs#L189) compiled. Fix the generator separately and compile fresh providers for inherited, disabled and partially overridden checks against both package forms. Keep the runtime method.
- **Listen after final close — reproduced.** Connect an in-memory calculator provider, call `Close()` in `OnEnd`, then deliver the peer's Close and drain the hub. The sequence was `OnEnd → OnClose → Listen` with `CloseReason == ClosedChannel`. [EndAndListen](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L335) resumes after the nested close. In a separate fix, check that the provider is still awaiting relisten and no newer session exists before sending Listen. Test that a normal remote close still sends exactly one Listen.
- **Control submission and events — reproduced with an injected driver.** [Acceptance](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L440) tests capacity, calls `GetRandomBytes()`, installs the session and calls [a void writer that catches `ChannelException`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L588). See the probe below. Fix this before moving the successful transition.
- **Queued send after session end — reproduced.** The [synchronous Close probe](#queued-send-probe) throws during the first drain. Fix this separately before moving the sender.
- The baseline dropped [deferred rejections](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L609) above the cap, and [a test expected that behavior](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L654). At 16,385 requests this left one caller waiting after writes resumed. The provider now closes that channel with `Overload` if a rejection would exceed the cap or cannot fit in a frame. Keep the 16,384 limit and retain the endpoint until the final Close commits or the transport fails.
- **Retry ownership.** [Negotiation](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L435) treats any capacity timer as a pending Open. The normal active path handles duplicate Opens before that check, and [session teardown cancels the timer](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L348) before invoking `OnEnd`. There is no confirmed missed Open on that path. Test a retry racing with a nested end and relisten. Keep one disposable 10 ms timer: drivers have no capacity callback. Give the pending Open its own identity so the timer can report only whether a wakeup is scheduled.

#### Queued send probe

Queue two calculator `Progress` notifications with 34,000-character ASCII notes. During the first driver `Send` following Open, inject a matching peer Close. Have `OnEnd` send `Progress("NEXT")`. [`SendQueue`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L488) dequeued that new message after `active` became null. `SendQueuedNotification` threw `NullReferenceException`. The capacity timer's `ChannelException` handler cannot catch this failure.

Capture an `ActiveSession` at entry to `SendPending`. Compare by reference before each rejection or notification dequeue, after a custom codec or synchronous write, before [continuing a direct `Send`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Channel/ProviderChannel.cs#L254) and before cancelling or rescheduling the retry. Check the same identity when a captured retry runs. On mismatch, stop without touching the new session's queue, registrations or route. Fail an uncommitted direct send for the retired session with a channel-end error. Preserve `finally` cleanup for a started frame and test that an interrupted transcode cannot commit a partial frame.

Add `should_stop_draining_after_session_end` in phase 0. Verify no exception from the drain, no old rejection on the new session, and exactly one `NEXT` after the next Ack commits. Repeat from a capacity retry, during the final queued item and with both reused and distinct connection IDs. An installed session still raises `OnEnd` if it ends during Ack submission or the initial drain. Suppress the obsolete `OnAck` even when this leaves an end event without an earlier application-level acceptance event.

#### Ack admission probe

Use the [calculator fixture](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/tests/QueuedBytesTests.cs#L831) with a manual clock, health checks disabled and an `IQueuingDriver`. Drain initial Listen, receive `FixtureSetup.CreateOpenBatch()`, change only the driver's `GetRandomBytes()` behavior, then restore free capacity, advance 20 ms and run the hub again. All three cases used the same 16 zero bytes for connection ID generation. The following observations are for this synthetic driver; they do not establish occurrence on a real socket.

| During `GetRandomBytes()` | Frames after initial Listen | Events | Final channel state |
|---|---|---|---|
| No change | One Ack | `OnAck` | Connection 1, open |
| Raise `QueuedBytes` to 16 MiB | None | `OnAck` | Connection 1, open |
| Call `transport.Disconnect()` | None | `OnClose(ConnectionLoss)`, then `OnAck` | Connection 1 **and** `CloseReason == ConnectionLoss` |

Add `should_delay_activation_until_ack_commit` and `should_ignore_acceptance_after_disconnect`. Keep the pending attempt separate from `ActiveSession`. Capture its identity, recheck after calling the driver, encode Ack with the **candidate's negotiated core minor**, and return a local admission result from the writer. Resume temporary pressure using the one acceptance slot. Fail permanently invalid output explicitly.

Provide an internal acceptance operation that installs the session after [`CommitFrame()` succeeds](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Egress.cs#L166) and before [`Commit` can call `Flush()`](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/dotnet/duplex-core/src/Transport/Transport.cs#L289). That operation updates only session identity, cached Ack and health. A driver can synchronously deliver peer input during the flush. Recheck the session after the flush and after draining pending notifications before raising `OnAck`. Local commit is sufficient; this driver has no peer receipt. The regular frame path keeps its existing `try/finally` cleanup. No additional callback allocation is needed on ordinary sends.

Apply the [lifetime rule](https://github.com/ayecue/typeport/blob/35e88164f5cc28551e8302e7c8f6b28e98233173/libs/duplex/SPEC.md#lifetime) separately to an Open awaiting a decision and a duplicate after activation. Ignore the same ID before checking compatibility while acceptance is in progress. Another compatible Open cannot replace it. Once active, replay Ack for a compatible repeat and return `Busy` for another compatible ID.

### Open questions

Are existing public C# property names and generated identifiers exempt from the verb rule? Preserve them for compatibility pending a decision. Use verb-led internal operations such as `GetSession()`, `HasCapacity()` and `IsIdle()`. A change to existing `Should_` tests or public names needs separate approval.
