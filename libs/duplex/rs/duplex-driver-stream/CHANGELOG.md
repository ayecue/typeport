# duplex-driver-stream

## 0.5.1 · 2026-12-16

### Patch changes

- typecast-json-ts, @typeport/typecast-json: Generate valid TypeScript JSON encoders for empty structs, including inherited empty structs.

## 0.5.0 · 2026-12-15

### Patch changes

- duplex-driver-process: `Command::spawn_plain` and `PlainProcess` are removed; start programs as workers with `Command::spawn`.
- typeport-generator-rs, typecast-binary-layout-rs, typedef-rs: The Rust generator no longer fails on a protocol or schema that imports a schema under an alias (`use releases as setup;`) and uses one of its unions or structs with text or lists, such as `union ReleaseTag { Latest, Exact { name: string } }`, in a field, an optional field or a list. It failed with "`Setup.ReleaseTagRef` is not a valid Ident"; the borrowed `ReleaseTagRef` type now has the path of the imported schema's module.

## 0.4.0 · 2026-12-14

### Patch changes

- duplex-driver-process: The host starts plain processes, processes without a duplex transport: `Command::spawn_plain` returns a `PlainProcess` whose standard output lines go to a callback, with standard input null and the same environment, standard error, tree kill, exit and kill on drop as a worker. `Command::hide_window(true)` starts a program without a console window on Windows (`CREATE_NO_WINDOW`); other systems open none. `ProcessThread::start` runs a worker the host started itself, through `Process::from_parts`, on a thread of its own.

## 0.3.0 · 2026-12-14

### Patch changes

- duplex-tokio: Dropping a `CallStream`, or the future of `LocalCaller::call`, now always drops the job without running it again. Before, a job that was woken at the same moment could run once more.
- @typeport/cli: `@typeport/cli` has eight optional `@typeport/cli-<platform>` dependencies at its own version. The package manager installs the one for the current platform, and all eight are released with `@typeport/cli`.
- typeport-cli: Each typeport release publishes the `reman-typeport` worker for schema and protocol folders on all eight platforms, the `reman-catalog.json` catalog for reman 1.1, and `SHA256SUMS` with the checksum of every release asset. The release no longer includes `reman-typeport-worker` or its `reman-plugin.json` manifest.
- reman-typeport: The `schema` and `duplex` ecosystems use the `reman-typeport` worker with reman 1.1. A repository configures `typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"` in `[catalogs]` instead of `[plugins.typeport]`. reman runs the lock command without a shell and passes each folder in `{folders}` as a separate argument.

## 0.2.0 · 2026-12-13

**Breaking:** `StreamDriver::from_stdio` is behind the new feature `stdio`, which is off by default; a program that
uses duplex over its standard input and output enables it (`duplex-driver-stream = { version = "0.2", features =
["stdio"] }`). Without it, the crate no longer depends on `rustix` or Tokio's `io-std`. `from_tcp`, `create_transport`,
`create_named_transport` and `PortDriver` need no feature.

`StreamDriver::from_reserved_stdio` (feature `stdio`) reserves standard output for the transport: from then on, what
the process prints to standard output, with `print!` and on Unix any library that writes to file descriptor 1, reaches
standard error, so stray output can no longer break the transport's batches.

`StreamDriver::disconnect_event` completes once the stream ends: its reader reached its end or failed, or a write
failed. A program that serves over the stream can end then, even when nothing it awaits watches its channels.

## 0.1.0 · 2026-12-12

First release.
