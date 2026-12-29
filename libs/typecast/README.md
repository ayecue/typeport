# Typecast

Add codecs to [Typedef](../typedef/) declarations with `typeport generate`. For example:

```sh
typeport generate ts schemas/settings --codec binary,json --out src/generated
```

Use the same schema major and encoding on both ends. Set the reader's minor to the version the writer used. See [codec formats](../../docs/codecs.md) and [generator options](../../docs/generation.md).

Typeport 1.0 generates binary codecs for encoding revision 1. For a locked revision 0 schema, run `typeport commit <folder>`, answer the migration questions and regenerate readers and writers for the new major. Keep the old decoder for stored revision 0 data. See [generating migrations across binary revisions](../../docs/generation.md#binary-encoding-revisions).

## Runtimes

| Component        | Rust                                       | TypeScript                                       | C#                                                      |
| ---------------- | ------------------------------------------ | ------------------------------------------------ | ------------------------------------------------------- |
| Shared contracts | [typecast-core](rs/typecast-core/)         | [@typeport/typecast-core](ts/typecast-core/)     | [Typeport.Typecast.Core](dotnet/typecast-core/)         |
| Binary           | [typecast-binary](rs/typecast-binary/)     | [@typeport/typecast-binary](ts/typecast-binary/) | [Typeport.Typecast.Binary](dotnet/typecast-binary/)     |
| JSON             | [typecast-json](rs/typecast-json/)         | [@typeport/typecast-json](ts/typecast-json/)     | [Typeport.Typecast.Json](dotnet/typecast-json/)         |
| Termbase         | [typecast-termbase](rs/typecast-termbase/) | —                                                | [Typeport.Typecast.Termbase](dotnet/typecast-termbase/) |
| Record streams   | [typecast-stream](rs/typecast-stream/)     | [@typeport/typecast-stream](ts/typecast-stream/) | [Typeport.Typecast.Stream](dotnet/typecast-stream/)     |

Use `LengthEnvelope` for binary records and `NewlineEnvelope` for JSON records. For a single .NET assembly, use the [source packages](../../docs/releasing.md#source-packages).

## Generators

The [binary](rs/typecast-binary-layout/) and [Termbase](rs/typecast-termbase-layout/) layouts assign flag bits, field positions and variant numbers. The language generators emit readers and writers from those layouts. [typecast-module-rs](rs/typecast-module-rs/) can also emit a separate binary codec for existing Rust types.

## Tests and generated files

- `make generate` updates bindings for the [shared schemas](../../tests/typedef/fixtures/) and [Termbase schemas](../../tests/typecast/fixtures/), including the [GreyScript fixtures](rs/typecast-termbase-greyscript/tests/fixtures/).
- Rust and C# read the same [Termbase samples](../../tests/typecast/termbase/).
- `make test-integration` compares integer encodings, string validation and decode errors across Rust, TypeScript and C#.
