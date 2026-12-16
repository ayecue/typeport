# duplex-tokio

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

- Dropping a `CallStream`, or the future of `LocalCaller::call`, now always drops the job without running it again. Before, a job that was woken at the same moment could run once more.
- @typeport/cli: `@typeport/cli` has eight optional `@typeport/cli-<platform>` dependencies at its own version. The package manager installs the one for the current platform, and all eight are released with `@typeport/cli`.
- typeport-cli: Each typeport release publishes the `reman-typeport` worker for schema and protocol folders on all eight platforms, the `reman-catalog.json` catalog for reman 1.1, and `SHA256SUMS` with the checksum of every release asset. The release no longer includes `reman-typeport-worker` or its `reman-plugin.json` manifest.
- reman-typeport: The `schema` and `duplex` ecosystems use the `reman-typeport` worker with reman 1.1. A repository configures `typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"` in `[catalogs]` instead of `[plugins.typeport]`. reman runs the lock command without a shell and passes each folder in `{folders}` as a separate argument.

## 0.2.0 · 2026-12-13

`LocalThread` runs a named thread with a current-thread runtime and a `LocalSet`, whose task owns `!Send` state built
on it, such as a transport and its channels. `LocalCaller`, from `LocalThread::caller` or `LocalCaller::serve` on an
existing `LocalSet`, runs closures on that task from any thread: `call` awaits the output, `call_sync` blocks for it
(and returns `CallError::WouldBlock` on a thread that runs a Tokio runtime), and `call_stream` returns a `CallStream`
of the items the job sends through its `CallWriter`, then its output. The stream's buffer is bounded, so a job waits
while its caller doesn't read, and dropping the stream or the future of `call` drops the job's future.

`ThreadSetup::spawn` starts a named thread that sets up its state before it runs, and returns once the thread
reported its setup through the `ThreadSetup` it gets (`succeed` or `fail`), or with an error that names the thread
when the setup panicked. `LocalThread` and `duplex-driver-process`'s `HandlerThread` start with it.

## 0.1.0 · 2026-12-12

First release.
