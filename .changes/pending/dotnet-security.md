---
dotnet/Typeport.Duplex.Core: minor
dotnet/Typeport.Duplex.Driver.Stream: minor
dotnet/Typeport.Duplex.Security: minor
dotnet/Typeport.Duplex.Security.Sources: minor
rs/duplex-cs: minor
---

`Typeport.Duplex.Security` encrypts .NET transports with the same Noise handshake as Rust and TypeScript, with optional identities and signed batches. `Transport`, `StreamDriver` and `TcpProvider` take it as `security`. Protocols that declare `security` now connect on .NET once their provider is regenerated; their generated code requires `Typeport.Duplex.GeneratedCode_0_6`.
