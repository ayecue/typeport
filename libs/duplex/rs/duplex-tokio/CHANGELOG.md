# duplex-tokio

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
