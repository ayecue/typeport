# Typeport.Duplex.Core

Descriptors and wire values of duplex protocols in C#: `ProtocolDefinition`, `MessageType`, `ExchangeType`,
`PayloadType`, `Flavour`, `Capabilities`, `SecurityLevel`, `VersionNumber`, and the enums and structs of batches and
frames. It contains no codecs, channels or I/O, and references only `Typeport.Typedef.Core`.

Applications reference `Typeport.Duplex.Client` to open connections or `Typeport.Duplex.Provider` to accept them, at the
same version as this package. `Typeport.Tools` generates the protocol code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/protocols.md](https://github.com/ayecue/typeport/blob/main/docs/protocols.md) describes protocol definitions. The
counterparts are the crate `duplex-core` and the npm package `@typeport/duplex-core`.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Core.Sources` contains the same library as C# sources, for projects that compile it
into their own assembly, such as Unity plugins.
