# duplex-driver-process

## 0.5.1 · 2026-12-16

### Patch changes

- typecast-json-ts, @typeport/typecast-json: Generate valid TypeScript JSON encoders for empty structs, including inherited empty structs.

## 0.5.0 · 2026-12-15

### Minor changes

- `Command::spawn_plain` and `PlainProcess` are removed; start programs as workers with `Command::spawn`.

### Patch changes

- typeport-generator-rs, typecast-binary-layout-rs, typedef-rs: The Rust generator no longer fails on a protocol or schema that imports a schema under an alias (`use releases as setup;`) and uses one of its unions or structs with text or lists, such as `union ReleaseTag { Latest, Exact { name: string } }`, in a field, an optional field or a list. It failed with "`Setup.ReleaseTagRef` is not a valid Ident"; the borrowed `ReleaseTagRef` type now has the path of the imported schema's module.

## 0.4.0 · 2026-12-14

### Minor changes

- The host starts plain processes, processes without a duplex transport: `Command::spawn_plain` returns a `PlainProcess` whose standard output lines go to a callback, with standard input null and the same environment, standard error, tree kill, exit and kill on drop as a worker. `Command::hide_window(true)` starts a program without a console window on Windows (`CREATE_NO_WINDOW`); other systems open none. `ProcessThread::start` runs a worker the host started itself, through `Process::from_parts`, on a thread of its own.

## 0.3.0 · 2026-12-14

### Patch changes

- duplex-tokio: Dropping a `CallStream`, or the future of `LocalCaller::call`, now always drops the job without running it again. Before, a job that was woken at the same moment could run once more.
- @typeport/cli: `@typeport/cli` has eight optional `@typeport/cli-<platform>` dependencies at its own version. The package manager installs the one for the current platform, and all eight are released with `@typeport/cli`.
- typeport-cli: Each typeport release publishes the `reman-typeport` worker for schema and protocol folders on all eight platforms, the `reman-catalog.json` catalog for reman 1.1, and `SHA256SUMS` with the checksum of every release asset. The release no longer includes `reman-typeport-worker` or its `reman-plugin.json` manifest.
- reman-typeport: The `schema` and `duplex` ecosystems use the `reman-typeport` worker with reman 1.1. A repository configures `typeport = "https://github.com/ayecue/typeport/releases/latest/download/reman-catalog.json"` in `[catalogs]` instead of `[plugins.typeport]`. reman runs the lock command without a shell and passes each folder in `{folders}` as a separate argument.

## 0.2.0 · 2026-12-13

First release: duplex workers, programs that a host starts and that speak duplex over their standard input and
output, with the transport `"stdio"` on both sides. Each side is a feature; neither is on by default.

- `host`: `Command` starts a worker with its arguments, folder and environment (`env_clear`, `env_allow`,
  `env_remove`, `env`), and its standard error captured as a tail, passed by lines, inherited or discarded.
  `Process` has the transport, the worker's id, exit and error output; `explain` adds the worker's exit and
  error output to the error of a call that failed when the connection ended; `stop(grace)` closes the channels and
  the worker's input, then kills the worker after the grace period; dropping it kills the worker. With
  `kill_tree(true)` a kill also ends the processes the worker started (its process group on Unix, its job object on
  Windows). `Command::spawn_on_thread` runs the transport on a thread of its own and returns a `ProcessThread`,
  whose `LocalCaller` calls the worker from any thread. `Process::from_parts` supervises a worker the host
  started itself, and `Process::in_process` one on a thread of the host, for tests.
- `worker`: `Worker::serve` runs a worker on a current-thread runtime with standard output reserved for the
  transport (what the program prints reaches standard error), the panic policy `PanicPolicy::Exit(101)` by default,
  and an end when the host closes its input. `HandlerThread` runs blocking handlers on a thread of their own, while
  the transport's thread continues responding to health checks: `respond` for a value, `stream` for items through a
  `ResponseWriter` with backpressure; a panic fails the call with the protocol's failure through its
  `TryFrom<HandlerError>`, and calls whose exchange completed while they waited are skipped.
