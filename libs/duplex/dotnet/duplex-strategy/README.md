# Typeport.Duplex.Strategy

Implement `IDeliveryStrategy<TOptions>` and call `transport.RegisterStrategy(strategy)` to choose which keyed updates to retain and when to send them. The transport stores the bytes.

In `Submit`, call `submission.Store(commit)` once. To replace a pending value for the same binding and key, pass its handle as `submission.Store(commit, previous)`.

Update the index, deadline and readiness in `commit(handle)`. It runs synchronously after `Submit` returns and capacity checks pass. On refusal the previous handle stays valid. See the [strategy contract](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#strategy-contract).

`netstandard2.1` · [Typeport.Duplex.Strategy.Sources](https://www.nuget.org/packages/Typeport.Duplex.Strategy.Sources)
