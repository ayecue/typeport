# Typeport.Typecast.Stream

Records of byte streams for typecast's codecs in C#: record streams and chunk assembly, for the code
[typeport](https://github.com/ayecue/typeport) generates.

It targets `netstandard2.1`; its counterparts are the crate `typecast-stream` and the npm package
`@typeport/typecast-stream`. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/codecs.md](https://github.com/ayecue/typeport/blob/main/docs/codecs.md) describes the records.

`Typeport.Typecast.Stream.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
