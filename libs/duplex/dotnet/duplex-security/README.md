# Typeport.Duplex.Security

Encryption for duplex transports of [typeport](https://github.com/ayecue/typeport) in C#: `NoiseSecurity` secures a
transport for `SecurityRole.Initiator` or `SecurityRole.Responder`, compatible with the `security` feature of the crate
`duplex-transport` and with `@typeport/duplex-security`.

```csharp
var security = new NoiseSecurity(
    SecurityRole.Responder,
    identity,
    NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey)
);
using var server = new TcpServer(hub, endpoint, accept, security);
```

It targets `netstandard2.1` and depends on
[BouncyCastle.Cryptography](https://www.nuget.org/packages/BouncyCastle.Cryptography). `TcpServer` is in
`Typeport.Duplex.Provider.Driver.Stream`; every other driver accepts the same `ITransportSecurity`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#security)
describes its options.

`Typeport.Duplex.Security.Sources` contains the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
