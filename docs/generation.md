# Code generation

`typeport generate` writes TypeScript, C#, Rust and GreyScript from the [committed versions](history.md) of schema and protocol folders. It uses the newest minor of the selected major, including an open version.

| Project                            | Installation                           |
| ---------------------------------- | -------------------------------------- |
| [TypeScript](#typescript-with-npm) | `npm install --save-dev @typeport/cli` |
| [C#](#c-with-msbuild)              | NuGet package `Typeport.Tools`         |
| [Rust](#rust)                      | `cargo install typeport-cli`           |

## `typeport.toml`

The command reads the nearest `typeport.toml` in the current folder or its parents. Paths are relative to the file.

```toml
roots = ["schemas"]

[[target]]
language = "ts"
folders = ["schemas/settings", "protocols/calculator"]
output = "src/generated"
codecs = ["binary", "json"]
role = "client"

[target.options]
suffix = ".generated"

[[target]]
language = "cs"
folders = ["schemas/settings"]
output = "dotnet/Generated"
codecs = ["binary", "termbase"]

[target.options]
namespace = "App.{Name}"
```

| Key          | Meaning                                                                                        |
| ------------ | ---------------------------------------------------------------------------------------------- |
| `language`   | `ts`, `cs`, `rs`, `greyscript` or a [custom language](#adding-a-language)                      |
| `folders`    | Schema and protocol folders                                                                    |
| `output`     | Output folder                                                                                  |
| `codecs`     | [Codecs](codecs.md) of schema types; without them, only the types are generated                |
| `major`      | Major to generate; default: newest                                                             |
| `role`       | `client` or `provider`; required for protocols                                                 |
| `migrations`      | Generate older majors and conversions: `false`/`"none"` (default), `true`/`"automatic"`, `"manual"`, or `"types"` |
| `migration_pairs` | Optional list of `[older, newer]` major pairs for direct jumps (e.g. `[[1, 3]]`)                                  |
| `roots`      | Folders to search for imports; replaces the file's `roots`. Default: the parent of each folder |
| `options`    | [Language options](#languages)                                                                 |

A protocol module contains one role. Use two targets to generate both. Unsupported codecs, roles, migrations and unknown options are errors, as are targets that write different content to the same file.

## The command

```sh
typeport generate                   # all targets
typeport generate ts                # the ts targets
typeport generate --check           # verify without writing
typeport generate cs schemas/settings --codec binary --option namespace=App.{Name} --out Generated
```

With folders, the command ignores `typeport.toml` and writes to the current folder unless `--out` is set.

| Flag                                                    | Meaning                                                               |
| ------------------------------------------------------- | --------------------------------------------------------------------- |
| `--out`, `--codec`, `--major`, `--role`, `--migrations` | Override the target; `--codec` accepts a comma-separated list                |
| `--migration-mode MODE`                                 | Set migration mode: `none`, `automatic`, `manual`, or `types`                |
| `--option NAME=VALUE`, `-o`                             | Set a language option to a TOML value or string; `NAME` can be dotted |
| `--root FOLDER`                                         | Override the import folders                                           |
| `--config FILE`                                         | Use another `typeport.toml`                                           |
| `--check`                                               | List outdated files and fail                                          |

Files are written only if their content changes. Line endings are LF; CRLF files are treated as unchanged.

### Languages

| Language     | Codecs                       | Roles                | Migrations |
| ------------ | ---------------------------- | -------------------- | ---------- |
| `ts`         | `binary`, `json`             | `client`, `provider` | Yes        |
| `cs`         | `binary`, `json`, `termbase` | `client`, `provider` | Yes        |
| `rs`         | `binary`, `json`, `termbase` | `client`, `provider` | Yes        |
| `greyscript` | `termbase` (required)        | None                 | No         |

With `migrations` enabled, Rust, TypeScript and C# generate bindings for older protocol majors for both roles. Providers also receive migration adapters unless `migrations = "types"` is used.

In templates, `{name}` is the folder name, `{Name}` its PascalCase form and `{snake}` its snake_case form.

#### Binary encoding revisions

Typeport 1.0 can generate binary codecs only for revision 1. If your last locked schema uses revision 0, `typeport commit <folder>` starts a new major. Answer the migration questions, then generate the new major's binary codec with migrations disabled. Keep the old decoder to read stored revision 0 bytes before converting the values.

When a schema migration includes a revision 0 major, TypeScript and C# reject `binary` because they generate the older module with the same codecs. To generate conversions separately, use a target without `binary`, for example `--codec json --migrations`. Rust's `--migrations` output embeds the old and new types without codecs. In all three languages, `--migration-mode types` generates separate modules with the requested codecs, so revision 0 still rules out `binary`.

Protocol modules always use the binary codec. If a protocol's older major uses revision 0, generate the newer major without `--migrations`; the error names the protocol version and its revision.

#### TypeScript

| Option       | Default           | Meaning                                                  |
| ------------ | ----------------- | -------------------------------------------------------- |
| `file`       | `{name}`          | File name without extension                              |
| `older_file` | `{name}.v{major}` | File name of older majors                                |
| `suffix`     |                   | Appended to file names and imports, such as `.generated` |
| `extension`  | `.js`             | Extension in imports; use an empty string for bundlers   |
| `packages`   |                   | Replacement import paths of runtime packages             |

| Folder                | Files                                                              |
| --------------------- | ------------------------------------------------------------------ |
| Schema `settings`     | `settings.ts`                                                      |
| Protocol `calculator` | `calculator.client.ts` or `calculator.provider.ts`                 |
| With migrations       | `calculator.v1.provider.ts`, `calculator.v1.provider.migration.ts` |

```toml
[target.options.packages]
"@typeport/typedef-core" = "../vendor/typedef-core.js"
```

Private imports are renamed if they conflict with schema names. Exported names stay the same.

#### C#

| Option                    | Default                                   | Meaning                                                                             |
| ------------------------- | ----------------------------------------- | ----------------------------------------------------------------------------------- |
| `namespace`               | `Generated`                               | Namespace template; protocols append `.Client` or `.Provider`, older majors `.V{n}` |
| `file`                    | `{Name}.g.cs`                             | Schema file                                                                         |
| `older_file`              | `{Name}.V{major}.g.cs`                    | Older major schema file                                                             |
| `migration_file`          | `{Name}.V{major}.Migration.g.cs`          | Schema migration adapter file                                                       |
| `protocol_file`           | `{Name}.{Role}.g.cs`                      | Protocol file; `{role}` is the lower-case role                                      |
| `older_protocol_file`     | `{Name}.V{major}.{Role}.g.cs`             | Older major protocol file                                                           |
| `protocol_migration_file` | `{Name}.V{major}.{Role}.Migration.g.cs`   | Protocol migration adapter file                                                     |

#### Rust modules

| Option                                               | Default          | Meaning                                                 |
| ---------------------------------------------------- | ---------------- | ------------------------------------------------------- |
| `modules`                                            | `super::{snake}` | Module path of an imported schema                       |
| `core`, `transport`, `channel`, `client`, `provider` |                  | Path of the `duplex_*` crate, if renamed or re-exported |

| Folder                   | Files                                                              |
| ------------------------ | ------------------------------------------------------------------ |
| Schema `settings`        | `settings.rs`                                                      |
| Protocol `calculator`    | `calculator_client.rs` or `calculator_provider.rs`                 |
| Schema with migrations   | `settings_v1_migration.rs`, which contains the older major         |
| Protocol with migrations | `calculator_v1_provider.rs`, `calculator_v1_provider_migration.rs` |

#### GreyScript

Generates modules for Grey Hack programs built with Greybel.

| Option         | Default                                                  | Meaning                                                                                                           |
| -------------- | -------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `file`         | `{name}.src`                                             | Module file                                                                                                       |
| `header`       | `// Generated by typeport from {source}; do not edit.\n` | Text before the code; must import the runtime as `termbase`                                                       |
| `encoders`     |                                                          | Unions to generate `encode_<variant>` functions for                                                               |
| `decoders`     |                                                          | Unions to generate decoders for                                                                                   |
| `variant_sets` |                                                          | Tables with `name`, `union`, `tag` and optional `comment`; each exports the indices of the variants with that tag |
| `runtime`      |                                                          | Table with `file`, `header` and `footer`; writes the runtime module once per target                               |

```toml
[[target]]
language = "greyscript"
folders = ["schemas/terminal-extension"]
output = "modules"
codecs = ["termbase"]

[target.options]
file = "termbase/{name}.src"
header = "// Generated; do not edit.\n#import termbase from \"greybel:termbase\"\n\n"
encoders = ["Command"]
decoders = ["Response"]

[target.options.runtime]
file = "termbase.src"
footer = "\nmodule.exports = termbase\n"

[[target.options.variant_sets]]
name = "TRANSACTION_COMMANDS"
union = "Command"
tag = "drawing"
```

Modules also export the enumerations and `MINOR`. Decoders accept only that minor. Types and names that GreyScript doesn't support are errors.

## TypeScript with npm

```sh
npm install --save-dev @typeport/cli
npm install @typeport/typedef-core @typeport/typecast-binary @typeport/typecast-json
npx typeport generate
```

Install the runtime of each codec you use. Protocols also need the [Duplex packages](../libs/duplex/ts/README.md#packages) of their role.

The binary is in an optional dependency for macOS, Windows and Linux (glibc and musl), each on x64 and ARM64. If optional dependencies are omitted, install the package named in the error or set `TYPEPORT_BINARY` to a binary.

## C# with MSBuild

```xml
<ItemGroup>
  <PackageReference Include="Typeport.Tools" Version="1.0.0" PrivateAssets="all" />
  <PackageReference Include="Typeport.Typecast.Binary" Version="1.0.0" />
  <PackageReference Include="Typeport.Typecast.Json" Version="1.0.0" />
  <PackageReference Include="Typeport.Duplex.Client" Version="1.0.0" />
</ItemGroup>

<ItemGroup>
  <TypeportSchema Include="schemas/settings" Codecs="binary;json" />
  <TypeportProtocol Include="protocols/calculator" Role="client" Major="1" />
  <TypeportRoot Include="schemas" />
</ItemGroup>
```

`Typeport.Tools` generates the files before compilation and adds them to the project. It doesn't read `typeport.toml`. Protocols need `Typeport.Duplex.Client` or `Typeport.Duplex.Provider`, or their `.Sources` packages. To generate both roles, add one item for each.

| Metadata    | Default                | Meaning                                                       |
| ----------- | ---------------------- | ------------------------------------------------------------- |
| `Codecs`    | `binary;json`          | Codecs of a schema                                            |
| `Role`      |                        | `client` or `provider`; required for protocols                |
| `Namespace` | `$(TypeportNamespace)` | Namespace template; protocols append `.Client` or `.Provider` |
| `Major`      | Newest                 | Major to generate                                                                    |
| `Migrations` | `false`                | `true`/`automatic`, `manual`, `types`, or `false` to also generate older majors      |

| Property            | Default                                              | Meaning                          |
| ------------------- | ---------------------------------------------------- | -------------------------------- |
| `TypeportOutput`    | `$(IntermediateOutputPath)typeport/`                 | Output folder                    |
| `TypeportNamespace` | `$(RootNamespace).Generated`                         | Default namespace template       |
| `TypeportRid`       | The build machine's                                  | Runtime identifier of the binary |
| `TypeportExe`       | `tools/$(TypeportRid)/typeport[.exe]` in the package | Path of the binary               |

Builds regenerate the files when a listed folder, the project file or the tool changes. Add imported schemas as `TypeportSchema` items so that their changes are detected and their types are generated.

## Rust

```toml
[[target]]
language = "rs"
folders = ["schemas/settings", "protocols/calculator"]
output = "src/generated"
codecs = ["binary", "json"]
role = "client"
```

Declare the generated modules as siblings so that `super::{snake}` finds imported schemas:

```rust
mod generated {
    pub mod calculator_client;
    pub mod settings;
}
```

Commit the generated files to source control. The crate needs these dependencies:

| Code      | Crates                                                                                                                            |
| --------- | --------------------------------------------------------------------------------------------------------------------------------- |
| All       | `typedef-core`                                                                                                                    |
| Codecs    | `typecast-core` and `typecast-binary`, `typecast-json` or `typecast-termbase`                                                     |
| Protocols | `typecast-core`, `typecast-binary`, `duplex-core`, `duplex-transport`, `duplex-channel`, and `duplex-client` or `duplex-provider` |

Applications also need a [driver crate](../libs/duplex/README.md#driver-features). [Startup order](../libs/duplex/README.md#startup-order) shows how to connect the generated code.

## The version marker

Generated code refers to a marker in each runtime package. If the installed runtime doesn't support the generated code, compilation fails with the name of the missing marker, such as `GENERATED_CODE_0_1`. Update the runtime or generate the code again.

| Runtime                        | Marker                                                                                      |
| ------------------------------ | ------------------------------------------------------------------------------------------- |
| `typedef-core`, JSON, Termbase | 0.1                                                                                         |
| Binary                         | 0.1; 0.6 with `string<utf16le>` in TypeScript and C#; 1.0 in Rust, also for `typecast-core` |
| Duplex                         | 1.0                                                                                         |

| Language   | Reference                                                                          |
| ---------- | ---------------------------------------------------------------------------------- |
| Rust       | `const _: () = typedef_core::GENERATED_CODE_0_1;`                                  |
| TypeScript | `import { GENERATED_CODE_0_1 as TYPEDEF_CORE_0_1 } from "@typeport/typedef-core";` |
| C#         | `[assembly: global::Typeport.Typedef.Core.GeneratedCode_0_1]`                      |

C# protocols also use `GeneratedClientCode_1_0` or `GeneratedProviderCode_1_0` of their role package.

A new marker is added when generated code and existing runtimes become incompatible. Its number is the first release that supports it. A runtime can export several markers. Markers are independent of schema and protocol versions.

Duplex 1.0 doesn't export the 0.1 and 0.6 markers: generate older bindings again.

## Generated files in CI

```sh
typeport generate --check
```

The command fails if a file is missing or outdated and prints the command that updates it. In this repository, run `make generate` and `git diff --exit-code`.

## Adding a language

Implement `DefinitionGenerator` from `typeport-generator-core`:

```rust
use serde::Deserialize;
use typeport_generator_core::{
    DefinitionGenerator, GenerationError, ModuleName, OutputFile, ProtocolModule, SchemaModule, Support,
};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GoOptions {
    pub package: String,
}

pub struct GoGenerator;

impl DefinitionGenerator for GoGenerator {
    type Options = GoOptions;

    fn name(&self) -> &'static str {
        "go"
    }

    fn describe_support(&self) -> Support {
        Support { codecs: vec!["json"], roles: Vec::new(), migrations: false }
    }

    fn name_file(&self, module: &ModuleName, _options: &GoOptions) -> String {
        format!("{}.go", module.name.to_snake())
    }

    fn generate_schema(&self, _module: &SchemaModule<'_>, _options: &GoOptions) -> Result<Vec<OutputFile>, GenerationError> {
        todo!()
    }

    fn generate_protocol(&self, _module: &ProtocolModule<'_>, _options: &GoOptions) -> Result<Vec<OutputFile>, GenerationError> {
        todo!()
    }
}
```

- `describe_support` lists the codecs, roles and migrations. A language without roles supports only schemas.
- `options` contains the target's `[target.options]`.
- File paths are relative to the output folder.
- Override `generate_schema_migration` and `generate_protocol_migration` to support migrations.
- Override `generate_target_files` to write files once per target, such as a runtime module.
- In tests, create modules with `SchemaModule::new` or `SchemaModule::from_schema` and the `with_*` methods.

Register the language in your own binary:

```rust
use std::process::ExitCode;

use typeport_cli::TypeportApp;

fn main() -> ExitCode {
    let registry = TypeportApp::create_builtin_registry().with_language(GoGenerator);

    TypeportApp::new(registry).run()
}
```

The features `ts`, `cs`, `rs` and `greyscript` of `typeport-cli` select the built-in languages. All are enabled by default. [`examples/custom-language`](../examples/custom-language) is a complete example.

## Crates

| Crate                                                           | Content                                                        |
| --------------------------------------------------------------- | -------------------------------------------------------------- |
| [`typeport-generator-core`](../libs/generator/core)             | Targets, folder loading, the language registry and file output |
| [`typeport-generator-ts`](../libs/generator/ts)                 | TypeScript generator                                           |
| [`typeport-generator-cs`](../libs/generator/cs)                 | C# generator                                                   |
| [`typeport-generator-rs`](../libs/generator/rs)                 | Rust generator                                                 |
| [`typeport-generator-greyscript`](../libs/generator/greyscript) | GreyScript generator                                           |
| [`typeport-cli`](../apps/cli)                                   | The `typeport` command                                         |

See [releasing.md](releasing.md) for how the packages are built.
