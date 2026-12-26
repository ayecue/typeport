# Typeport.Duplex.Strategy.Batch

`BatchPlanner`, the ordered planner of duplex transports in C#. It arranges committed frames in batches, shares each
batch between the channels and divides large frames into fragments. `Typeport.Duplex.Transport` always uses it, so an
application needs no reference to this package.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Strategy.Batch.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
