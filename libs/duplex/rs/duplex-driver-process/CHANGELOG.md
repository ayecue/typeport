# duplex-driver-process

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
