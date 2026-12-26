# typecast

The codecs of typedef values and their generators: the binary, JSON and termbase encodings, and records of byte streams
([docs/codecs.md](../../docs/codecs.md)). A codec's runtime reads and writes values; its generators add the encode and
decode code to the declarations that typedef generates; `typeport generate --codec` selects them
([docs/generation.md](../../docs/generation.md)).

## Rust crates (`rs/`)

| Crate | Contents |
|---|---|
| [`typecast-core`](rs/typecast-core) | The contracts of the codecs: encoding traits, record envelopes and their errors |
| [`typecast-binary`](rs/typecast-binary) | The binary encoding: positional fields after their flags, varints, borrowed reads, `LengthEnvelope` |
| [`typecast-json`](rs/typecast-json) | The JSON encoding: camelCase fields, reads that report the path, line and column of a failure, `NewlineEnvelope` |
| [`typecast-termbase`](rs/typecast-termbase) | The termbase encoding: numbers separated by commas, concatenated strings, unit lists in 15-bit characters |
| [`typecast-stream`](rs/typecast-stream) | Records of byte streams: incremental reads, shared buffers, outbound records and chunk assembly |
| [`typecast-module-rs`](rs/typecast-module-rs) | The Rust module of a schema major: the declarations with the codecs a target lists, as `typeport generate rs` writes it; `RustBinaryCodecModule` generates a separate binary codec module for types declared in another module |
| [`typecast-binary-layout`](rs/typecast-binary-layout), [`typecast-termbase-layout`](rs/typecast-termbase-layout) | The layouts the generators share: flag bits, field blocks by minor, variant and member numbers |
| [`typecast-rs`](rs/typecast-rs), [`typecast-ts`](rs/typecast-ts), [`typecast-cs`](rs/typecast-cs) | The codec-neutral parts of the generators of each language: requirement arguments and patterns |
| `typecast-binary-layout-{rs,ts,cs}` | The code generation the binary-layout codecs (binary, termbase) share, per language |
| `typecast-{binary,json,termbase}-{rs,ts,cs}` | The generator of each codec in each language (termbase in Rust and C#) |
| [`typecast-termbase-greyscript`](rs/typecast-termbase-greyscript) | The GreyScript encoders and decoders of termbase unions, and the GreyScript termbase runtime (`GreyScriptCodec::RUNTIME`) |

## TypeScript packages (`ts/`)

| Package | Contents |
|---|---|
| [`@typeport/typecast-core`](ts/typecast-core) | Record envelopes of byte streams and their errors |
| [`@typeport/typecast-binary`](ts/typecast-binary) | `BinaryReader`, `BinaryWriter` and `LengthEnvelope` |
| [`@typeport/typecast-json`](ts/typecast-json) | `JsonReader`, `JsonWriter`, the value codecs of generated classes and `NewlineEnvelope` |
| [`@typeport/typecast-stream`](ts/typecast-stream) | `RecordStream` and `ChunkAssembler` |

## .NET projects (`dotnet/`)

| Project | Contents |
|---|---|
| [`Typeport.Typecast.Core`](dotnet/typecast-core) | Record envelopes, stream errors and imported-minor tables |
| [`Typeport.Typecast.Binary`](dotnet/typecast-binary) | The binary reader, writer, value codecs and length envelope |
| [`Typeport.Typecast.Json`](dotnet/typecast-json) | The JSON reader, writer, value codecs and newline envelope |
| [`Typeport.Typecast.Stream`](dotnet/typecast-stream) | Record streams and chunk assembly |
| [`Typeport.Typecast.Termbase`](dotnet/typecast-termbase) | The termbase reader, writer and escapes |

The libraries target `netstandard2.1`. The `sources/` project beside each `src/` packs `Typeport.Typecast.*.Sources`, the
project's `.cs` files for projects that compile them into their own assembly
([docs/releasing.md](../../docs/releasing.md#source-packages)).

## Tests and generated files

From the repository root:

```sh
cargo nextest run -p typecast-json            # one crate
pnpm --filter @typeport/typecast-json test
dotnet test --project libs/typecast/dotnet/typecast-json/tests/Typeport.Typecast.Json.Tests.csproj
make generate                                 # rewrites every generated file the generator tests check
```

The generator crates' tests write the codecs of typedef's [fixtures](../typedef/fixtures) and of the termbase fixtures
(`rs/typecast-termbase/tests/fixtures`) to `rs/typecast-{binary,json}/tests/support/*.generated.rs`,
`ts/typecast-{binary,json}/test/*.generated.ts` and `dotnet/typecast-*/tests/Generated/*.g.cs`; each runtime's tests
compile them and read and write the same values. The GreyScript codecs of the termbase fixtures are written to
`rs/typecast-termbase-greyscript/tests/generated/*.src` (`UPDATE_GREYSCRIPT=1`); this repository has no GreyScript
interpreter, so Greybel's tests run them. The termbase fixtures in
`dotnet/typecast-termbase/tests/Fixtures` (texts, floats, a scene and minors) are read by both the Rust and the C# tests.
