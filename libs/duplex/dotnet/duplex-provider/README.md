# Typeport.Duplex.Provider

Accepts connections of duplex protocols in C#. The provider code that
[typeport](https://github.com/ayecue/typeport) generates from a protocol definition derives from its `ProviderChannel`.
It supports declared handshake decisions (`HandleOpen` returning `OpenDecision<TAck, TDenial>`), notifications, and
typed unary and streaming exchanges in both directions. Add a driver, such as `Typeport.Duplex.Provider.Driver.Stream`.

It targets `netstandard2.1` and requires the same version of `Typeport.Duplex.Core`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries.

`Typeport.Duplex.Provider.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
