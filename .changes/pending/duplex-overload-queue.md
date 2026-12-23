---
rs/duplex-core: patch
ts/@typeport/duplex-core: patch
dotnet/Typeport.Duplex.Core: patch
---

Messages queued before a connection are no longer lost when 16 MiB already await transmission. A provider responds to an `Open` once its `Ack` can be written; before, it became active although the client never received the `Ack`. Queued messages stay in order until they can be written, and new messages fail as `Overload` until then.

In TypeScript, health checks and `close` no longer throw `Overload`.
