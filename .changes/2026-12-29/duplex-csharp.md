---
rs/duplex-cs: patch
rs/typeport-cli: patch
dotnet/Typeport.Duplex.Core: patch
dotnet/Typeport.Duplex.Core.Sources: patch
dotnet/Typeport.Duplex.Security: patch
dotnet/Typeport.Duplex.Security.Sources: patch
dotnet/Typeport.Typecast.Binary: patch
dotnet/Typeport.Typecast.Binary.Sources: patch
---

Generated C# providers apply the protocol's health check overrides through `HealthCheck.ApplyOverrides`. The Duplex and Typecast source packages can compile in a project that imports `System.IO` through implicit usings.

Providers wait for the Ack to commit before activating a session. A close during notification delivery no longer permits queued messages to cross into a replacement session. If the provider cannot report a rejection within the frame limit or would need more than 16,384 deferred rejections, it closes the affected channel with `Overload` so callers can finish.

A custom codec that rejects a request as `Invalid` without a violation now produces a decodable `HandlerFailure` rejection.
