# Changelog

## 1.0.0 · 2026-12-29

### Minor changes

- Implement `IOrderedStrategy` to choose flush thresholds and assign byte budgets to ready routes.

- Register `IDeliveryStrategy<TOptions>` with the transport. Call `submission.Store(commit, previous)` for replacements and `submission.Store(commit)` for new values. Publish the handle and scheduling state in `commit` after admission succeeds.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.
