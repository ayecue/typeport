# Typeport.Typedef.Core

The runtime of the C# code that [typeport](https://github.com/ayecue/typeport) generates from typedef schemas: tags,
validation, values and overlays.

It targets `netstandard2.1`; its counterparts are the crate `typedef-core` and the npm package `@typeport/typedef-core`.
`Typeport.Tools` generates the code before each build
([docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild));
[docs/schemas.md](https://github.com/ayecue/typeport/blob/main/docs/schemas.md) describes the schema language.

`Typeport.Typedef.Core.Sources` carries the same library as C# sources, for projects that compile it into their own
assembly, such as Unity plugins.
