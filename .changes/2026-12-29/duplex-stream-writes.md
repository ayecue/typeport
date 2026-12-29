---
rs/duplex-channel: none
rs/duplex-scheduler: none
rs/duplex-transport: none
rs/typecast-binary: none
ts/@typeport/typecast-binary: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-channel: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
dotnet/Typeport.Duplex.Channel: none
dotnet/Typeport.Duplex.Channel.Sources: none
---

Duplex reduces per-item work on streams. TypeScript can validate and copy frames of up to 32 bytes without creating a temporary view. .NET passes typed state to the segment encoder to avoid a closure per item. Rust removes an extra async wrapper around output waits and releases each wait on completion or cancellation. The wire format and flow control are unchanged.

Rust stream writes now borrow codec metadata, encode short lengths inline and restore the frame buffer to the outbox in the same step that commits the frame. TypeScript writes synchronous segments without allocating a permit object and rechecks the exchange after capacity and codec callbacks. .NET reuses the item's codec operations, skips empty notification work and allocates a list node only for a writer behind another writer.

Response credit waits pause the handler timeout. Waiting for transport capacity still counts. Rust resumes the unused interval when a pending send is dropped, handles cancellation during clock callbacks and rechecks deadlines after other exchanges time out. Tokio timers measure from scheduling. Rust `send_all` now reads the clock for each item on timed responses, which costs throughput but prevents a slow iterator from extending the deadline.
