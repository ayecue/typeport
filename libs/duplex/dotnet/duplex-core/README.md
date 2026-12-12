# Typeport.Duplex.Core

The provider side of duplex protocols in C#: channels, frames, protocols, transports and the hub that the provider code
[typeport](https://github.com/ayecue/typeport) generates from a protocol definition runs on. It handles notifications in
both directions; exchanges that wait for a response are not implemented.

It targets `netstandard2.1`; its counterparts are the crate `duplex-core` and the npm package `@typeport/duplex-core`,
the client side. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/protocols.md](https://github.com/ayecue/typeport/blob/main/docs/protocols.md) describes protocol definitions, and
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) what the
provider implements.

`Typeport.Duplex.Core.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
