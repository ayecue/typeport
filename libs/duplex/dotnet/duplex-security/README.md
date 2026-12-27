# Typeport.Duplex.Security

`NoiseSecurity` encrypts a transport. Without a verifier it accepts any peer. This TCP server pins the client's public key:

```csharp
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.Security;

var verify = NoiseSecurity.CreatePinnedKeyVerifier(clientPublicKey);
var security = new NoiseSecurity(SecurityRole.Responder, identity, verify);
using var server = new TcpServer(hub, endpoint, accept, security);
```

Use a 32-byte Ed25519 secret for `identity` and `SecurityRole.Initiator` on the connecting side. Both peers must agree on [batch signing](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#security).

`netstandard2.1` · [Typeport.Duplex.Security.Sources](https://www.nuget.org/packages/Typeport.Duplex.Security.Sources)
