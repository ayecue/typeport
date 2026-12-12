# typeport

Versioned types and protocols, defined once and used from Rust, TypeScript and C#.

- **typedef**: a schema language for structs, unions, enumerations, constants and tags. Each schema folder records a
  history of its versions: a minor only appends, everything else is a new major with a migration from the previous
  one. Generators write the declarations of a major in each language. [libs/typedef/](libs/typedef),
  [docs/schemas.md](docs/schemas.md), [docs/history.md](docs/history.md)
- **typecast**: the codecs of typedef values (binary, JSON and termbase) and records of byte streams, with generators
  that add the codecs to the generated declarations. [libs/typecast/](libs/typecast), [docs/codecs.md](docs/codecs.md)
- **duplex**: protocols between a client and a provider, with request/response and streaming messages, handshakes,
  version negotiation, health checks and security, over streams, HTTP, WebSocket, workers or memory.
  [libs/duplex/](libs/duplex), [docs/protocols.md](docs/protocols.md), [libs/duplex/SPEC.md](libs/duplex/SPEC.md)

```text
use typedef 1.0;

struct Settings {
    name: string(1..=32),
    max_chars: u32 = 160000,
    level: Level = Info,
}

enum Level { Info, Warning, Error }
```

```sh
# Writes src/generated/settings.rs, checked in like the TypeScript and C# files; --check fails when it is stale.
typeport generate rs schemas/settings --codec json --out src/generated
```

## Packages

| | Rust (crates.io) | TypeScript (npm) | C# (NuGet) |
|---|---|---|---|
| typedef runtime | `typedef-core` | `@typeport/typedef-core` | `Typeport.Typedef.Core` |
| Binary codec | `typecast-binary` | `@typeport/typecast-binary` | `Typeport.Typecast.Binary` |
| JSON codec | `typecast-json` | `@typeport/typecast-json` | `Typeport.Typecast.Json` |
| Termbase codec | `typecast-termbase` | | `Typeport.Typecast.Termbase` |
| Byte-stream records | `typecast-stream` | `@typeport/typecast-stream` | `Typeport.Typecast.Stream` |
| Codec contracts | `typecast-core` | `@typeport/typecast-core` | `Typeport.Typecast.Core` |
| duplex runtime | `duplex-core` | `@typeport/duplex-core` | `Typeport.Duplex.Core` |
| Stream driver | `duplex-driver-stream` | `@typeport/duplex-driver-stream` | `Typeport.Duplex.Driver.Stream` |
| Other drivers | `duplex-driver-http`, `-websocket`, `-web`, `-memory` | `@typeport/duplex-driver-http`, `-websocket`, `-worker` | |
| The `typeport` command | `typeport-cli` | `@typeport/cli` | `Typeport.Tools` (with MSBuild targets) |
| Generation | `typeport-generator-core`, `-ts`, `-cs`, `-rs`, `-greyscript` | | |
| Test support | `duplex-test-support` | | |

The C# libraries target `netstandard2.1`; `Typeport.*.Sources` packages carry the sources of `Typeport.Typedef.Core`,
the five `Typeport.Typecast.*` libraries, `Typeport.Duplex.Core` and `Typeport.Duplex.Driver.Stream` for projects that
compile them into their own assembly, such as Unity plugins
([docs/releasing.md](docs/releasing.md#source-packages)). The generator crates of each
language (`typedef-{rs,ts,cs}`, `typecast-*-{rs,ts,cs}`, `typecast-termbase-greyscript`, `duplex-{rs,ts,cs}`) write the
code, and `typeport-generator-{ts,cs,rs,greyscript}` compose them for `typeport generate`.

## The `typeport` command

`typeport` records the versions of schema and protocol folders in their `.history` folders, and generates code from
them:

```sh
cargo install --path apps/cli
typeport status|commit|lock|check|show|diff <folders>
typeport generate [ts|cs|rs|greyscript] [folders] [--check]
```

[docs/history.md](docs/history.md) describes the workflow and the history format, [docs/generation.md](docs/generation.md)
`typeport.toml`, the npm and MSBuild packages, generated Rust modules, the version marker of generated code and how to
add a language.

## reman plugin

[reman](https://github.com/ayecue/reman) versions and releases schema and protocol folders through
`reman-typeport-worker`, which the release workflow builds for the eight platforms of `typeport` and attaches to the
GitHub release with the manifest `reman-plugin.json`. [apps/reman-worker/README.md](apps/reman-worker/README.md)
describes the configuration and the release assets.

## Repository

One Cargo workspace (`Cargo.toml`), one pnpm workspace (`package.json`, `pnpm-workspace.yaml`) and one .NET solution
(`Typeport.slnx`) span the three parts; `.cargo/config.toml` gives the crates the `TYPEDEF`, `TYPECAST`, `DUPLEX`,
`DUPLEX_TS` and `DUPLEX_DOTNET` folders. The libraries are in `libs/` (`typedef`, `typecast`, `duplex` and
`generator`), the `typeport` command and the VS Code highlighter in `apps/`, and the example of adding a language in
`examples/`. The reman worker (`apps/reman-worker`) and its ecosystems (`libs/reman-plugins`) form a Cargo workspace of
their own, on the published typeport and reman crates. The [Makefile](Makefile) runs the checks:

```sh
make install    # pnpm packages, Playwright's Chromium, .NET tools and packages
make lint       # clippy, nightly rustfmt (both Cargo workspaces), ESLint, Prettier, CSharpier, the history checks
make test       # nextest (both Cargo workspaces), TypeScript typecheck and Vitest, dotnet test
make generate   # rewrites the generated files the generator tests check
make lint-op    # op-lint, locally, from a checkout next to this repository
make test-npm   # packs @typeport/cli and builds a TypeScript project with it (also test-nuget, test-cargo)
```

It needs Rust (and nightly rustfmt), cargo-nextest, Node 24 with pnpm, and the .NET 10 SDK. CI
([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs the same checks on Linux, macOS and Windows.

Each published project has a `CHANGELOG.md`; changes for the next release go to [`.changes/`](.changes/README.md).
All packages share one version; [docs/releasing.md](docs/releasing.md) describes releases and publishing.

## License

MIT, see [LICENSE](LICENSE).
