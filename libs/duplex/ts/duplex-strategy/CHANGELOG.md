# Changelog

## 1.0.0 · 2026-12-29

### Minor changes

- Implement `OrderedStrategy` to choose flush thresholds and assign byte budgets to ready routes.

- Implement `DeliveryStrategy` separately from ordered batch planning. Pass a commit callback to `submission.store(commit, previous?)` and publish the handle, deadline and readiness in that callback. The writer invokes it only after admission succeeds.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.
