# duplex-core

## 0.2.0 · 2026-12-13

A handler that panics under a scheduler that catches panics, such as `TokioScheduler`, no longer stops the dispatch
of its thread. Before, the hub stayed marked as active and the transport as queued, so no later message of any
transport on that thread reached its handler while health checks still succeeded. Now the hub and the transport
recover their state as the panic unwinds: the panicking call is rejected with `DroppedMessage`, and the work queued
behind it and every later message are dispatched.

## 0.1.0 · 2026-12-12

First release.
