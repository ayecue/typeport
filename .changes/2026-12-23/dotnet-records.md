---
dotnet/Typeport.Typecast.Binary: minor
dotnet/Typeport.Duplex.Driver.Stream: patch
---

`LengthEnvelope.WriteHeader` appends a length prefix to an existing binary writer. The Duplex stream driver reuses that writer across direct and queued writes, avoiding per-record header allocations.
