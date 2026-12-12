# typedef

The schema language, its version histories and the code generated from it: a `model.schema` declares structs, unions,
enumerations, constants and tags ([docs/schemas.md](../../docs/schemas.md)); its `.history` folder records each version
([docs/history.md](../../docs/history.md)); generators write the Rust, TypeScript and C# declarations of a major, and
typecast adds the codecs to them. `typeport generate` runs the generators
([docs/generation.md](../../docs/generation.md)).

## Rust crates (`rs/`)

| Crate | Contents |
|---|---|
| [`typedef-schema-definition`](rs/typedef-schema-definition) | The lexer, parser, model and checks of the schema language |
| [`typedef-schema-history`](rs/typedef-schema-history) | History format 4: the `.history` folders, their records and footers, and the generated notes |
| [`typedef-schema`](rs/typedef-schema) | Versions, imports, fingerprints, migration pairing and the commit, lock and check workflow |
| [`typedef-commands`](rs/typedef-commands) | The history commands (`status`, `commit`, `lock`, `check`, `show`, `diff`) that the [`typeport`](../../apps/cli) command runs |
| [`typedef-core`](rs/typedef-core) | The runtime of generated Rust code: tag tables, bytes and fixed-width values, validation of bounds, lengths and patterns |
| [`typedef-rs`](rs/typedef-rs) | The Rust declarations of a schema's types, constants and migrations |
| [`typedef-ts`](rs/typedef-ts) | The TypeScript declarations: classes, enums, constants, field metadata and tag tables |
| [`typedef-cs`](rs/typedef-cs) | The C# declarations: classes, enums, constants, properties, defaults and type metadata |
| [`typedef-test-support`](rs/typedef-test-support) | The fixtures of [`fixtures/`](fixtures) and the generated-file checks of the generator tests |

## TypeScript package (`ts/`)

[`@typeport/typedef-core`](ts/typedef-core) is the runtime of generated TypeScript: the body of generated classes, tag
and field metadata (`Tag.find`, `FieldMetadata.findByTag`), validation and pattern tables.

## .NET project (`dotnet/`)

[`Typeport.Typedef.Core`](dotnet/typedef-core) (namespace `Typeport.Typedef.Core`) is the runtime of generated C#: tags,
validation, values and overlays. It targets `netstandard2.1`. `dotnet/typedef-core/sources` packs
`Typeport.Typedef.Core.Sources`, its `.cs` files for projects that compile them into their own assembly
([docs/releasing.md](../../docs/releasing.md#source-packages)).

## Fixtures

[`fixtures/`](fixtures) contains the schema folders the tests read: `declarations.schema` declares one item of every kind
and is compiled in every language; the folders record histories with minors (`fill`, `gauge`, `ruler`), majors and
migrations (`conversion`, `migration`), imports (`limits`, `panel`, `screen`) and the shapes of application schemas
(`catalog`).

## Highlighting

[`apps/vscode/`](../../apps/vscode) is a local VS Code extension that highlights `model.schema` and `model.protocol`
files.

## Tests and generated files

From the repository root:

```sh
cargo nextest run -p typedef-schema           # one crate
pnpm --filter @typeport/typedef-core test
dotnet test --project libs/typedef/dotnet/typedef-core/tests/Typeport.Typedef.Core.Tests.csproj
make generate                                 # rewrites every generated file the generator tests check
```

The generator tests of `typedef-rs`, `typedef-ts` and `typedef-cs` write the declarations of the fixtures to
`rs/typedef-core/tests/support/*.generated.rs`, `ts/typedef-core/test/*.generated.ts` and
`dotnet/typedef-core/tests/Generated/*.g.cs`, and each language's runtime tests compile and run them.
