# reman worker

[reman](https://github.com/ayecue/reman)'s ecosystems of typeport's definitions, and the worker that serves them:

| Crate | Folder | What it is |
|---|---|---|
| `reman-es-schema` | `libs/reman-plugins/reman-es-schema` | typedef schemas: folders of a `model.schema` and its `.history`, versioned by their history |
| `reman-es-duplex` | `libs/reman-plugins/reman-es-duplex` | duplex protocols: folders of a `model.protocol`, with the `model.schema` folders of their workspace |
| `reman-typeport-worker` | `apps/reman-worker` | The worker program serving both over reman's `reman-worker` protocol |

A repository whose `reman.toml` declares `language = "schema"` or `"duplex"` workspaces names the worker as a plugin.
The plugin's `source` is the manifest of a typeport release (`releases/download/v<version>/reman-plugin.json` names
one release, `releases/latest/download/reman-plugin.json` the newest); `reman plugins update` pins its binaries in
`reman.lock` and `reman plugins install` downloads the one for this platform:

```toml
[plugins.typeport]
source = "https://github.com/ayecue/typeport/releases/latest/download/reman-plugin.json"
ecosystems = ["schema", "duplex"]

# `release prepare` locks the open versions of the released definitions and of the schemas they import.
[languages.duplex]
lock = "typeport lock --with-imports --root schemas {folders}"

[languages.schema]
lock = "typeport lock --with-imports --root schemas {folders}"
```

A repository can build the worker from a typeport checkout instead:

```toml
[plugins.typeport]
path = "../typeport/apps/reman-worker/target/debug/reman-typeport-worker"
build = "cargo build --quiet --manifest-path ../typeport/apps/reman-worker/Cargo.toml -p reman-typeport-worker"
ecosystems = ["schema", "duplex"]
```

A version of a definition is the newest heading of its `.history`, which `typeport commit` records; reman never
writes one.

## Workspace

`apps/reman-worker/Cargo.toml` is the root of a Cargo workspace of the worker and the crates in `libs/reman-plugins`,
apart from typeport's root workspace. They depend on reman's crates from crates.io, which depend on typeport's
`duplex-core`, `duplex-driver-stream`, `typecast-binary`, `typecast-core` and `typedef-core` from crates.io. In the
root workspace, those copies would sit next to the path crates of the same names and versions, so `cargo update -p
duplex-core` would be ambiguous, and a `--workspace` build would unify reman's features (`preserve_order` of
`serde_json` and `toml`) into typeport's own crates. No duplex type crosses between reman's worker API and typeport's
crates.

None of the crates is published (`publish = false`): the worker ships as release assets. Its workspace version follows
typeport's: the root `scripts/versions.mjs` checks it and sets it with the others, then updates the workspace's
`Cargo.lock`. `scripts/release.mjs` reads the root workspace only. `make lint` and `make test` include the
workspace (`make lint-reman-worker`, `make test-reman-worker`), and CI runs its build, clippy, rustfmt and tests on
Linux, macOS and Windows.

## Releases

The release workflow (`.github/workflows/release.yml`) builds `reman-typeport-worker` for the eight platforms of the
typeport binary, and `scripts/reman-plugin.mjs` writes the artifact `reman-plugin`: a binary per target triple,
`reman-typeport-worker-<target>[.exe]`, and the manifest `reman-plugin.json` with their URLs and SHA-256 hashes, for
the release `v<version>` of typeport's version. A run started with `publish` attaches them to that GitHub release,
uploading only the assets it lacks; `node scripts/release.mjs publish` uploads the files of the downloaded
`reman-plugin/` folder the same way. To write them locally:

```sh
cargo build --release --manifest-path apps/reman-worker/Cargo.toml -p reman-typeport-worker
node apps/reman-worker/scripts/reman-plugin.mjs --version 0.1.1 --base-url http://127.0.0.1:8000 --out assets \
  --binary "$(rustc --print host-tuple)=apps/reman-worker/target/release/reman-typeport-worker"
```
