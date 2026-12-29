---
dotnet/Typeport.Duplex.Transport.Stream: none
dotnet/Typeport.Duplex.Transport.Stream.Sources: none
---

`StreamDriver.Dispose()` lets an accepted record finish writing even when input is paused or full. The five-second close timeout and explicit `Abort()` still interrupt a blocked write.
