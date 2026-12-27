# Typeport

Define versioned data types and protocols once. Generate Rust, TypeScript and C# bindings from the same definitions.

| Library                      | Purpose                                           | Reference                                                                  |
| ---------------------------- | ------------------------------------------------- | -------------------------------------------------------------------------- |
| [Typedef](libs/typedef/)     | Data types, constraints and migrations            | [Schemas](docs/schemas.md) · [History](docs/history.md)                    |
| [Typecast](libs/typecast/)   | Binary, JSON and Termbase codecs, record framing  | [Codecs](docs/codecs.md)                                                   |
| [Duplex](libs/duplex/)       | Requests, notifications and streams between peers | [Protocols](docs/protocols.md) · [Wire specification](libs/duplex/SPEC.md) |
| [Generator](libs/generator/) | Language targets, codecs and protocol bindings    | [Generation](docs/generation.md)                                           |

## Generate a type

Install the CLI from this checkout with `cargo install --path apps/cli`. Create `schemas/settings/model.schema`:

```text
use typedef 1.0;

struct Settings {
    name: string(1..=32),
    max_chars: u32 = 160000,
}
```

```sh
typeport commit schemas/settings
typeport generate rs schemas/settings --codec json --out src/generated
```

Commit `model.schema` and its `.history/` together. Use `ts` or `cs` for the other targets. Run `typeport check schemas/settings` to validate history. Add `--check` to the generation command to detect stale output.

## Runtime packages

| Component     | Rust                   | TypeScript                       | .NET                            |
| ------------- | ---------------------- | -------------------------------- | ------------------------------- |
| CLI           | `typeport-cli`         | `@typeport/cli`                  | `Typeport.Tools`                |
| Types         | `typedef-core`         | `@typeport/typedef-core`         | `Typeport.Typedef.Core`         |
| Binary        | `typecast-binary`      | `@typeport/typecast-binary`      | `Typeport.Typecast.Binary`      |
| JSON          | `typecast-json`        | `@typeport/typecast-json`        | `Typeport.Typecast.Json`        |
| Client        | `duplex-client`        | `@typeport/duplex-client`        | `Typeport.Duplex.Client`        |
| Provider      | `duplex-provider`      | `@typeport/duplex-provider`      | `Typeport.Duplex.Provider`      |
| OpenTelemetry | `duplex-opentelemetry` | `@typeport/duplex-opentelemetry` | `Typeport.Duplex.OpenTelemetry` |

See [Duplex](libs/duplex/) for drivers and delivery policies, [monitoring](docs/monitoring.md) for metrics and tracing, and [source packages](docs/releasing.md#source-packages) for .NET plugins.

[Contributing](CONTRIBUTING.md) · [Integration tests](tests/) · [Benchmarks](bench/) · [Releases](docs/releasing.md) · [MIT license](LICENSE)
