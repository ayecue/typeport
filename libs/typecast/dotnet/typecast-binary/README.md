# Typeport.Typecast.Binary

The binary encoding of typedef values in C#: the reader, writer, value codecs and length envelope that the code
[typeport](https://github.com/ayecue/typeport) generates with the `binary` codec calls.

It targets `netstandard2.1`; its counterparts are the crate `typecast-binary` and the npm package
`@typeport/typecast-binary`. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/codecs.md](https://github.com/ayecue/typeport/blob/main/docs/codecs.md) describes the encoding.

`Typeport.Typecast.Binary.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
