---
rs/typecast-binary: none
dotnet/Typeport.Typecast.Binary: none
dotnet/Typeport.Typecast.Binary.Sources: none
---

Rust writes UTF-16LE directly into the output buffer. The .NET UTF-8 writer avoids a temporary byte array except when an unbounded writer must check a pattern before changing its output.
