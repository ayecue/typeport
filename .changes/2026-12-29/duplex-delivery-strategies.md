---
rs/duplex-core: minor
rs/duplex-strategy: minor
rs/duplex-strategy-batch: minor
rs/duplex-strategy-snapshot: minor
rs/typecast-binary: minor
ts/@typeport/duplex-core: minor
ts/@typeport/duplex-strategy: minor
ts/@typeport/duplex-strategy-batch: minor
ts/@typeport/duplex-strategy-snapshot: minor
ts/@typeport/typecast-binary: minor
dotnet/Typeport.Duplex.Core: minor
dotnet/Typeport.Duplex.Core.Sources: minor
dotnet/Typeport.Duplex.Strategy: minor
dotnet/Typeport.Duplex.Strategy.Sources: minor
dotnet/Typeport.Duplex.Strategy.Batch: minor
dotnet/Typeport.Duplex.Strategy.Batch.Sources: minor
dotnet/Typeport.Duplex.Strategy.Snapshot: minor
dotnet/Typeport.Duplex.Strategy.Snapshot.Sources: minor
dotnet/Typeport.Typecast.Binary: minor
---

Duplex channels can request a prompt flush or publish keyed snapshots of explicitly selected notifications. Pending snapshots share the transport byte budget and have per-type limits and expiry. Ordinary sends retain ordered batching. The wire format is unchanged.

Core includes the strategy contracts and ordered planner as dependencies. Applications can register independent delivery strategies on the same transport and bind each declared notification to one strategy. The optional snapshot package manages key replacement, expiry, scheduling and statistics. The binary writers support size-limited encoding for delivery candidates.
