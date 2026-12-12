# Typeport.Typecast.Json

The JSON encoding of typedef values in C#: the reader, writer, value codecs and newline envelope that the code
[typeport](https://github.com/ayecue/typeport) generates with the `json` codec calls.

It targets `netstandard2.1`; its counterparts are the crate `typecast-json` and the npm package
`@typeport/typecast-json`. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/codecs.md](https://github.com/ayecue/typeport/blob/main/docs/codecs.md) describes the encoding.

`Typeport.Typecast.Json.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
