# Typeport.Typecast.Json

Use `Codecs="json"` on a `TypeportSchema` item to generate C# JSON codecs. `JsonReader.Parse` creates a reader. `ReadDocument` checks that the input contains one complete value. The writer quotes 64-bit integers to preserve precision across runtimes.

Target: `netstandard2.1`. [JSON format](https://github.com/ayecue/typeport/blob/main/docs/codecs.md#json) · [Source package](https://www.nuget.org/packages/Typeport.Typecast.Json.Sources)
