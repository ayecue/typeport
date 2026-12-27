# Typeport.Duplex.Provider

Accept connections with a generated `ProviderChannel` and a [provider driver](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#packages). Match the version of `Typeport.Duplex.Core` to Provider.

For a declared handshake, override `HandleHandshake` to return a `ValueTask<HandshakeDecision<TAck, TDenial>>`. The default handler refuses with `UnhandledMessage`. Protocols without a handshake accept automatically.

After `OnEnd` the channel can accept another connection. `OnClose` ends listening permanently.

`netstandard2.1` · [Typeport.Duplex.Provider.Sources](https://www.nuget.org/packages/Typeport.Duplex.Provider.Sources)
