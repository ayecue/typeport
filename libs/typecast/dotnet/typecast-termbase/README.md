# Typeport.Typecast.Termbase

The termbase encoding of typedef values in C#, for channels that carry only printable text: the reader, writer and
escapes that the code [typeport](https://github.com/ayecue/typeport) generates with the `termbase` codec calls.

It targets `netstandard2.1`; its counterparts are the crate `typecast-termbase` and, in GreyScript, the runtime of
`typecast-termbase-greyscript`. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/codecs.md](https://github.com/ayecue/typeport/blob/main/docs/codecs.md) describes the encoding.

`Typeport.Typecast.Termbase.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
