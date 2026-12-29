# Typedef

Declare types, constraints and defaults in `model.schema`. Commit each schema change with `typeport commit <folder>`. Keep the resulting `.history/` with the model.

New majors use binary encoding revision 1. If the last locked version uses revision 0, `typeport commit` starts a new major even when the declarations are unchanged.

[Schema syntax](../../docs/schemas.md) · [Versioning and migrations](../../docs/history.md) · [Code generation](../../docs/generation.md) · [VS Code highlighting](../../apps/vscode/)

## Runtimes

Generated code uses these packages for field metadata, tags and validation:

| Target     | Package                                                                                                        |
| ---------- | -------------------------------------------------------------------------------------------------------------- |
| Rust       | [typedef-core](rs/typedef-core/)                                                                               |
| TypeScript | [@typeport/typedef-core](ts/typedef-core/)                                                                     |
| C#         | [Typeport.Typedef.Core](dotnet/typedef-core/) or [Typeport.Typedef.Core.Sources](dotnet/typedef-core/sources/) |

Add [Typecast](../typecast/) to encode or decode values.

## Schema tools

- [typedef-schema-definition](rs/typedef-schema-definition/) parses and validates declarations.
- [typedef-schema-history](rs/typedef-schema-history/) reads and writes version records.
- [typedef-schema](rs/typedef-schema/) resolves imports, classifies changes and plans migrations.
- [typedef-commands](rs/typedef-commands/) implements the CLI history commands.
- [typedef-rs](rs/typedef-rs/), [typedef-ts](rs/typedef-ts/) and [typedef-cs](rs/typedef-cs/) generate declarations.

## Tests and generated files

The generator tests compare their output with the source compiled by each runtime suite. After changing a [shared schema](../../tests/typedef/fixtures/), run `make generate` and review the diff. `make test-integration` checks field tags, overlays and minor versions across all three runtimes.
