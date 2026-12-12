# Typeport.Typecast.Core

The contracts of typecast's codecs in C#: record envelopes, stream errors and imported-minor tables, which the code
[typeport](https://github.com/ayecue/typeport) generates and the codec packages use.

It targets `netstandard2.1`; its counterparts are the crate `typecast-core` and the npm package
`@typeport/typecast-core`. `Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/codecs.md](https://github.com/ayecue/typeport/blob/main/docs/codecs.md) describes the codecs.

`Typeport.Typecast.Core.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
