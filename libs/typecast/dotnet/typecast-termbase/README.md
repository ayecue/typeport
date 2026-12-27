# Typeport.Typecast.Termbase

Use `Codecs="termbase"` on a `TypeportSchema` item for text-only channels. Send both `TermbaseWriter.Values` and `Buffer`. Pass them in that order to `TermbaseReader`. Send the writer's schema minor separately and reject unsupported newer minors before reading.

Target: `netstandard2.1`. [Termbase format](https://github.com/ayecue/typeport/blob/main/docs/codecs.md#termbase) · [Source package](https://www.nuget.org/packages/Typeport.Typecast.Termbase.Sources)
