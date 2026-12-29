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

Ordered sends share one batch planner and byte limit per transport. Install the role-specific snapshot package for replaceable notifications. Expired keys accept new values immediately.

Custom TypeScript and .NET strategies must pass a commit callback to `submission.store` or `IDeliverySubmission.Store`. Update the handle, deadline and readiness in that callback. A refused replacement leaves the original value intact. A full destination makes the sender wait or returns `Overload`.

TypeScript finishes submitting accepted frames if a strategy throws. Deferred selection and deadline errors go to the strategy's registered error handler.

TypeScript and .NET snapshot selection and expiry preserve replacements made during a callback. Invalidating a key or releasing a binding inside the callback removes its byte charge only once.
