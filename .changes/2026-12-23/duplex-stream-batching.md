---
ts/@typeport/duplex-core: minor
ts/@typeport/duplex-driver-stream: minor
---

The Node stream driver groups stream items, credit updates and response endings written by promise continuations in the same turn. Short batches use one buffer for the length and payload. The wire format and credit rules are unchanged.

Custom TypeScript drivers can opt into this scheduling with `deferStreamFlush`. Existing drivers keep their current flush behavior.
