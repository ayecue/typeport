# Typeport.Duplex.Client

Opens connections of duplex protocols in C#. The client code that
[typeport](https://github.com/ayecue/typeport) generates from a protocol definition derives from its `ClientChannel`.
Add a driver, such as `Typeport.Duplex.Client.Driver.Stream`.

A channel opens one connection with optional handshake payloads (`Ack` and `Denial`), supporting notifications and typed
unary and streaming exchanges in both directions (including responding to provider requests with no provider assembly
installed). It queues traffic until acknowledged, and closes permanently when the provider refuses it, stops responding,
or closes the connection. `VersionRefusal` reports whether the provider or the client needs an update.

It targets `netstandard2.1` and requires the same version of `Typeport.Duplex.Core`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries.

`Typeport.Duplex.Client.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
