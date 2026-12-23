---
rs/duplex-core: patch
ts/@typeport/duplex-core: minor
ts/@typeport/duplex-driver-stream: patch
ts/@typeport/typecast-stream: minor
---

Rust and TypeScript Duplex check the 1 ms processing budget between handlers. Rust also transfers pending work to another scheduler if the connection due to run it is dropped.

The Node stream driver can reuse storage for split batches of fragments. TypeScript receivers opt in with `receiveReusable`, and `RecordStream.process` accepts an optional callback for assembled records. Returning `true` releases the array for reuse.

The TypeScript frame encoder calls the negotiated payload codec directly, avoiding a callback allocation for each message and stream item.
