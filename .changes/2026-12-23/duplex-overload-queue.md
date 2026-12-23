---
rs/duplex-core: patch
ts/@typeport/duplex-core: patch
dotnet/Typeport.Duplex.Core: patch
---

Messages queued before a connection are no longer lost when 16 MiB already await transmission. A provider responds to an `Open` once its `Ack` can be written; before, it became active although the client never received the `Ack`. Queued messages stay in order until they can be written. Once connected, new messages fail as `Overload` until then.

Stream credit, cancellations and rejections are no longer lost at this limit; they are written once there is capacity. Deferred credit is discarded with its stream. Before, a stream could stall, a canceled request could keep running, and a rejected request could remain without a response.

In TypeScript, health checks, `close`, cancellations and reads from a stream no longer throw `Overload`.

TypeScript no longer grants credit for items read after the end of their stream.
