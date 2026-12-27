# Typeport worker for reman

`reman-typeport` reads versions and lock status from `.history/*.data`. The `schema` workspace tracks `model.schema` folders. The `duplex` workspace also supports `model.protocol`.

## Configure a repository

Add the catalogs and lock commands to the root `reman.toml`:

```toml
[catalogs]
reman = "https://github.com/ayecue/reman/releases/latest/download/reman-catalog.json"
typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"

[languages.schema]
lock = "typeport lock --with-imports --root schemas {folders}"

[languages.duplex]
lock = "typeport lock --with-imports --root schemas {folders}"
```

Set `language = "schema"` under `[workspace]` in `schemas/reman.toml`. Use `"duplex"` for protocols. Run `reman workers update` to write `reman.lock`, then `reman workers install`.

## Develop the worker

The worker and its [ecosystem library](ecosystem/) share a separate Cargo workspace. From the repository root, run `make test-reman-worker` to test both. Run `scripts/install-workers.sh` to install the local build before [release checks](../../docs/releasing.md).
