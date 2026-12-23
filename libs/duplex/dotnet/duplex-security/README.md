# Typeport.Duplex.Security

Encryption for the duplex providers of [typeport](https://github.com/ayecue/typeport) in C#: `NoiseSecurity` secures a
transport as the crate `duplex-core` and the npm package `@typeport/duplex-core` do.

```csharp
var security = new NoiseSecurity(
    SecurityRole.Responder,
    identity,
    NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey)
);
var provider = new TcpProvider(hub, endpoint, accept, security);
```

It targets `netstandard2.1` and depends on
[BouncyCastle.Cryptography](https://www.nuget.org/packages/BouncyCastle.Cryptography).
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#security)
describes its options.

`Typeport.Duplex.Security.Sources` contains the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
