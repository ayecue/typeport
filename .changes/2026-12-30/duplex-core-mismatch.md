---
rs/duplex-transport: patch
rs/duplex-channel: patch
rs/duplex-client: patch
rs/duplex-provider-driver-http: none
ts/@typeport/duplex-transport: patch
ts/@typeport/duplex-channel: patch
ts/@typeport/duplex-client: patch
dotnet/Typeport.Duplex.Transport: patch
dotnet/Typeport.Duplex.Channel: patch
dotnet/Typeport.Duplex.Client: patch
---

Report `VersionMismatch` when a client and provider run different Duplex core majors, such as 0.6 and 1.0, instead of retrying until `Timeout`. Providers refuse core 1 clients, and clients close when a provider of another core major listens. Secure transports report `VersionMismatch` instead of `Insecure`. The client's version refusal identifies the peer to update.
