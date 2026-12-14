# duplex-driver-stream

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
