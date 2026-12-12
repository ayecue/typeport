---
dotnet/Typeport.Typedef.Core.Sources: patch
dotnet/Typeport.Typecast.Core.Sources: patch
dotnet/Typeport.Typecast.Binary.Sources: patch
dotnet/Typeport.Typecast.Json.Sources: patch
dotnet/Typeport.Typecast.Stream.Sources: patch
dotnet/Typeport.Typecast.Termbase.Sources: patch
dotnet/Typeport.Duplex.Core.Sources: patch
---

First release: the C# sources of the library as content files that compile into the project referencing the package,
with no assembly, for projects that ship one assembly, such as Unity plugins. Each package depends on the source
packages of the libraries its library references.
