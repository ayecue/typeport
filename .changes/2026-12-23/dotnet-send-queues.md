---
dotnet/Typeport.Duplex.Core: minor
dotnet/Typeport.Duplex.Driver.Stream: patch
---

A .NET TCP client that stops reading no longer blocks the other connections of its hub. `StreamDriver` writes a batch of up to 2 KiB immediately when the socket polls as writable, and queues other batches for a writer thread per connection. Batches of up to 16 KiB share one write with their length header. `StreamDriver.Dispose` writes the batches already sent before it closes the stream, for at most 5 seconds.

Channels fail new writes as `Overload` once 16 MiB await transmission, including the bytes a driver reports through the new `IQueuingDriver.QueuedBytes`. An `Overload` thrown by a send inside a router's method drops that message instead of ending the hub's thread.
