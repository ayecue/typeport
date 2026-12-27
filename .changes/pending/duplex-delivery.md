---
rs/duplex-strategy-snapshot: none
rs/duplex-transport: none
ts/@typeport/duplex-strategy-snapshot: none
ts/@typeport/duplex-transport: none
dotnet/Typeport.Duplex.Strategy.Snapshot: none
dotnet/Typeport.Duplex.Strategy.Snapshot.Sources: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
---

Snapshot delivery avoids repeated scans of pending frames when ordered traffic limits each selection to one frame. Connections sharing an outbox preserve the order of committed frames. TypeScript and .NET keep that order when a strategy throws and prevent an unfinished selection from accepting frames from a replacement session that reuses the same route.

If a strategy writes an ordered message during selection, the writer sends every frame already selected before that message and ends the selection for that peer. Rust also avoids copying the payload when encoding a single complete frame in place.
