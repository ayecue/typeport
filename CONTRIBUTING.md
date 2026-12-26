# Contributing

## The repository

The Rust, TypeScript and C# packages share a Cargo workspace (`Cargo.toml`), a pnpm workspace (`package.json`,
`pnpm-workspace.yaml`) and a .NET solution (`Typeport.slnx`). `.cargo/config.toml` gives the crates the `TYPEDEF`,
`TYPECAST`, `DUPLEX`, `DUPLEX_TS` and `DUPLEX_DOTNET` folders. `libs/` contains the `typedef`, `typecast`, `duplex` and
`generator` libraries. `apps/` contains the `typeport` command, its npm and NuGet packages, the reman worker and the
VS Code highlighter. `examples/` shows how to add a language. The reman worker (`apps/reman-worker`) is a separate
Cargo workspace that uses the published reman crates.

Development requires Rust with nightly rustfmt, cargo-nextest, Node 24 with pnpm, the .NET 10 SDK, and
[reman](https://github.com/ayecue/reman) 1.3 (`cargo install reman-cli --version 1.3.0 --locked`).

## Checks

The [Makefile](Makefile) runs them:

```sh
make install                # pnpm packages, Playwright's Chromium, .NET tools and packages
scripts/install-workers.sh  # reman's workers, and the reman worker of this checkout; again after changing it
make lint                   # clippy, nightly rustfmt (both Cargo workspaces), ESLint, Prettier, CSharpier,
                            # the history checks, and `reman check`
make test                   # nextest (both Cargo workspaces), TypeScript typecheck and Vitest, dotnet test
make generate               # rewrites the generated files the generator tests check
make lint-op                # op-lint, locally, from a checkout next to this repository
make test-npm               # packs @typeport/cli and builds a TypeScript project with it (also test-nuget)
make test-cargo             # generates and builds a Rust project against local crates
make test-packages          # builds TypeScript, C# and Rust projects from the packed packages alone
```

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs the same checks on Linux, macOS and Windows.

## Change files

A pull request that changes a package must include a change file for CI's "Release check":

```sh
reman change rs/typedef-core:minor -m "What changed, for the users of the package."
```

Release preparation updates each package's `CHANGELOG.md` from the change files. See [.changes/](.changes/README.md)
and [docs/releasing.md](docs/releasing.md).
