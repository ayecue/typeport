# Typeport.Duplex.Driver.Stream

Byte streams for the duplex providers of [typeport](https://github.com/ayecue/typeport) in C#: `StreamDriver` for
batches with length headers over a `System.IO.Stream`, and `TcpProvider`.

It targets `netstandard2.1`; its counterpart is the crate `duplex-driver-stream`, whose `StreamDriver::from_tcp` writes
the same batches.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
provider.

`Typeport.Duplex.Driver.Stream.Sources` carries the same library as C# sources, for projects that compile it into their
own assembly, such as Unity plugins.
