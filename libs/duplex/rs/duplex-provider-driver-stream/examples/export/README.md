# Sampling Duplex transports

Run `cargo run -p duplex-provider-driver-stream --example export`.
The example opens an in-memory stream, takes periodic samples on a Tokio `LocalSet`,
closes the peer, and prints the final report and shutdown totals.

## Using the adapter

Copy `batch.rs`, `sampler/` and `worker/` as sibling modules. All three forbid
unsafe code. Add `duplex-transport`, `duplex-metrics-transport`,
`duplex-metrics-channel` and `duplex-event-log` as dependencies. Enable `sync`
and `time` on `tokio`. Run `finish` and `shutdown` on a Tokio runtime with
time enabled. Before preparing the stream, select `with_metrics()` and/or
`with_logging(level, capacity)` on `TransportOptions`. Select channel metrics
separately with `ChannelOptions::with_metrics()` before attaching the provider.
Reusing options on a server creates independent readers for each connection.

```rust
let worker = worker::ExportWorker::start(4, 2, 128, || {}, |batch| {
    batch.write(&mut std::io::stderr().lock())
})?;
```

The limits are four concurrent samplers, two outstanding batches across all
samplers and 128 combined transport and channel registrations per sampler.
All limits must be positive and slots cannot exceed samplers. Invalid limits
return `io::ErrorKind::InvalidInput`. The first callback runs once on the
export thread. The demo supplies `priority::Priority::lower` for a best-effort
priority hint on macOS, iOS, Linux and Windows. Omit `priority.rs` and its
`thread-priority` dependency when using the empty callback above.

Register one `Sampler` per scheduler with `worker.register()`. Keep it on the
owner and call `tick(Instant::now())` from one interval (one second here)
with missed ticks set to `Skip`. Before `owner.start()`, pass `transport.metrics()` and
`transport.take_log_reader()` to `add_transport`, and `channel.metrics()` to
`add_channel` for selected channels. Each registration returns an ID local to
that sampler. Correlate reports by `(sampler_id, registration_id)`; a channel
registration ID is independent of `ChannelMetrics::channel` and wire IDs.

- `Disabled` means the registration supplied no reader. `Idle` means the
  sampler has no registrations; suspend the interval until it has readers.
- `Full` means a registration limit was reached. `Failed` means the worker
  stopped or failed. Keep serving connections if export is unavailable.
- `Skipped` leaves readers untouched. At most one batch per sampler can be
  outstanding through the end of the sink call. Requesters take turns. If
  an earlier requester misses its turn, a contender can expire that request
  on its next attempt with credit available.
- `Submitted` hands off up to 32 transports, 16 events per transport and 32
  channels. `sample_interval_ns` is elapsed nanoseconds since that reader's
  previous sample, or since registration for the first sample. Rates use
  actual elapsed time and require two usable samples. `lost` counts log
  events evicted before reading.

## Stopping

Close connections while their scheduler can still run, then call `finish`
on each sampler with a monotonic deadline. `skipped_ticks` counts unsuccessful
attempts to obtain credit, including final retries. `remaining_registrations`
and `unread_events` count readers and buffered events left when sampling stops.
Dropping a sampler releases its registration after any outstanding batch.

Call `shutdown` on the worker with a separate deadline. All handles stop
accepting registrations and batches. The worker drains queued batches until
the deadline and exits even if handles remain. `failures` counts sink errors
and panics, `discarded` counts failed or abandoned batches, and `outstanding`
counts a sink call still in progress at shutdown. Neither step joins the
thread. A running sink cannot be interrupted; give it its own I/O timeout.
On single-threaded hosts, use a host worker or a nonblocking cooperative sink.

Keep a clone of a metrics reader for the final local sample.
`Ended` gauges describe the start of teardown. `Detached` means the owner
disappeared without an observed end. Use `ChannelMetricsReader::read_detailed`
on demand to scan the exchange arena for writers blocked on credit.
