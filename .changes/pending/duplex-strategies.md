---
rs/duplex-core: none
rs/duplex-strategy: none
rs/duplex-strategy-batch: none
rs/duplex-strategy-snapshot: none
rs/duplex-client-strategy: none
rs/duplex-client-strategy-batch: none
rs/duplex-client-strategy-snapshot: none
rs/duplex-provider-strategy: none
rs/duplex-provider-strategy-batch: none
rs/duplex-provider-strategy-snapshot: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-strategy: none
ts/@typeport/duplex-strategy-batch: none
ts/@typeport/duplex-strategy-snapshot: none
ts/@typeport/handle-error: none
ts/@typeport/duplex-client-strategy: none
ts/@typeport/duplex-client-strategy-batch: none
ts/@typeport/duplex-client-strategy-snapshot: none
ts/@typeport/duplex-provider-strategy: none
ts/@typeport/duplex-provider-strategy-batch: none
ts/@typeport/duplex-provider-strategy-snapshot: none
dotnet/Typeport.Duplex.Core: none
dotnet/Typeport.Duplex.Core.Sources: none
dotnet/Typeport.Duplex.Strategy: none
dotnet/Typeport.Duplex.Strategy.Sources: none
dotnet/Typeport.Duplex.Strategy.Batch: none
dotnet/Typeport.Duplex.Strategy.Batch.Sources: none
dotnet/Typeport.Duplex.Strategy.Snapshot: none
dotnet/Typeport.Duplex.Strategy.Snapshot.Sources: none
dotnet/Typeport.Duplex.Client.Strategy: none
dotnet/Typeport.Duplex.Client.Strategy.Sources: none
dotnet/Typeport.Duplex.Client.Strategy.Batch: none
dotnet/Typeport.Duplex.Client.Strategy.Batch.Sources: none
dotnet/Typeport.Duplex.Client.Strategy.Snapshot: none
dotnet/Typeport.Duplex.Client.Strategy.Snapshot.Sources: none
dotnet/Typeport.Duplex.Provider.Strategy: none
dotnet/Typeport.Duplex.Provider.Strategy.Sources: none
dotnet/Typeport.Duplex.Provider.Strategy.Batch: none
dotnet/Typeport.Duplex.Provider.Strategy.Batch.Sources: none
dotnet/Typeport.Duplex.Provider.Strategy.Snapshot: none
dotnet/Typeport.Duplex.Provider.Strategy.Snapshot.Sources: none
---

Separate ordered batch planning and optional delivery policy contracts into distinct modules across the Rust, TypeScript, and .NET strategy packages (`duplex-strategy`, `duplex-strategy-batch`, `duplex-strategy-snapshot`), with direct unit tests covering bundles, fragment ranges, share rotation, snapshot admission, limits, selection, and expiry.

Rust clients and providers each use their own typed sender and batch policy. To offer keyed snapshots, import `SnapshotExt` from `duplex-client-strategy-snapshot` or `duplex-provider-strategy-snapshot` for the sending role.

TypeScript clients and providers use separate sender contracts and ordered batch policies. Both share one planner and byte budget per transport. For keyed notifications, import `ClientSnapshots` from `@typeport/duplex-client-strategy-snapshot` or `ProviderSnapshots` from `@typeport/duplex-provider-strategy-snapshot`. Ordinary sends need neither snapshot package.

.NET clients and providers use the batch policy of `Typeport.Duplex.Client.Strategy.Batch` or `Typeport.Duplex.Provider.Strategy.Batch`. For keyed notifications, reference `Typeport.Duplex.Client.Strategy.Snapshot` or `Typeport.Duplex.Provider.Strategy.Snapshot`, register `Snapshots` on the transport, then call `ClientSnapshots.Bind` or `ProviderSnapshots.Bind`. For custom keyed strategies, call `GetSession` on the channel after each connection.

Custom TypeScript strategies must use `offer.store(commit, previous?)`. In .NET, `void IOffer.Store(Action<object> commit, object? previous = null)` replaces the method that returned a handle. Move updates to the pending handle, deadline and readiness into `commit(handle)`. Transport invokes it only after the strategy returns and the final capacity check succeeds.

TypeScript Transport finishes writing frames accepted before a strategy throws. Synchronous callers receive the exception. For deferred selection and deadline callbacks, `handleError.invoke(strategy, error)` calls the registered strategy handler. Transport reports unhandled errors to the console so an exception on a later turn cannot interrupt submission.

At the exact expiry boundary, the transport advances due work before offering a key. An already processed deadline cannot repeatedly schedule immediate callbacks or hide another strategy's future deadline. After a successful partial selection, the transport reconsiders an unchanged overdue deadline if that strategy still has frames to send. Drivers that guarantee capacity notifications no longer need fallback polling.
