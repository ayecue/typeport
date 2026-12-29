---
rs/duplex-transport: none
ts/@typeport/duplex-transport-worker: none
dotnet/Typeport.Duplex.Provider.Driver.Http: none
dotnet/Typeport.Duplex.Provider.Driver.Http.Sources: none
---

The TypeScript worker transport and .NET HTTP provider use less memory per connection by storing related flags in a bitmask. The Rust transport uses a bitmask to track capacity requests and independent waits for records and delivery. The public APIs and wire format are unchanged.
