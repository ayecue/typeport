---
rs/duplex-core: patch
ts/@typeport/duplex-core: minor
ts/@typeport/duplex-driver-stream: patch
ts/@typeport/typecast-stream: minor
dotnet/Typeport.Duplex.Core: minor
---

Rust and TypeScript Duplex check the 1 ms processing budget between handlers. Rust also transfers pending work to another scheduler if the connection due to run it is dropped.

The .NET hub handles at most 1024 messages or 1 ms of messages per task, and alternates between its transports. Before, a transport handled every message of a batch before another transport could run. `Transport.Receive` can now return before all messages of its batch are handled; the remaining ones run as hub tasks, or are dropped if the transport disconnects first, as in Rust and TypeScript.

The .NET hub alternates between tasks and due timers. Before, timers such as health checks waited until no task was left, which sustained traffic could delay indefinitely. An interval that is overdue by several periods now runs once instead of once per period.

The Node stream driver can reuse storage for split batches of fragments. TypeScript receivers opt in with `receiveReusable`, and `RecordStream.process` accepts an optional callback for assembled records. Returning `true` releases the array for reuse.

The TypeScript frame encoder calls the negotiated payload codec directly, avoiding a callback allocation for each message and stream item.
