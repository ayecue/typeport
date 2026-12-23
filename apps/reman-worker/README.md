# reman worker

`reman-typeport` lets [reman](https://github.com/ayecue/reman) version and release typeport's definitions: the
ecosystem `schema`, folders of a `model.schema`, and the ecosystem `duplex`, folders of a `model.protocol` with the
schema folders beside them. The worker reads the newest version and its lock state from the `.history/*.data`
records written by Typeport. Generated `.notes` files do not determine the release version.

## Using it

A repository names typeport's catalog next to reman's in its root `reman.toml`, declares its definition folders as
workspaces, and gives reman the command that locks the open versions of a release:

```toml
[catalogs]
reman = "https://github.com/ayecue/reman/releases/latest/download/reman-catalog.json"
typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"

[languages.duplex]
lock = "typeport lock --with-imports --root schemas {folders}"

[languages.schema]
lock = "typeport lock --with-imports --root schemas {folders}"
```

```toml
# schemas/reman.toml
[workspace]
language = "schema"
```

`reman workers update` locks the worker in `reman.lock`, and `reman workers install` downloads it for the platform.

## This folder

| Folder | Crate | What it is |
|---|---|---|
| `.` | `reman-typeport` | The worker program, which serves both ecosystems |
| `ecosystem` | `reman-es-typeport` | `DefinitionEcosystem`, the ecosystems `schema` and `duplex` of typeport's definitions |

It is a Cargo workspace of its own, on the published reman crates, apart from the root workspace. Its tests start the
worker as reman does (`cargo nextest run --manifest-path apps/reman-worker/Cargo.toml --workspace`). It is released with
typeport, as release assets for the eight platforms of `typeport` and the catalog `reman-catalog.json`
([docs/releasing.md](../../docs/releasing.md)).

typeport's own repository runs the worker of its commit: `scripts/install-workers.sh` builds it and installs it with
reman's workers.
