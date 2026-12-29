# Exporting Duplex metrics and events

Run `cargo run -p duplex-provider-driver-stream --example export`. A Tokio `LocalSet` samples an in-memory connection. A native thread writes batches to stderr. After the peer closes, stdout reports unread events and unfinished work.

## Set up the exporter

Keep `batch.rs`, `sampler/` and `worker/` together. Enable Tokio `sync` and `time`. The first callback runs once on the export thread. [The example](main.rs) lowers thread priority there; use an empty callback to omit `priority.rs`.

```rust
let worker = worker::ExportWorker::start(4, 2, 128, || {}, |batch| {
    batch.write(&mut std::io::stderr().lock())
})?;
```

This allows four samplers, two batches in flight in total and 128 registrations per sampler across transports and channels. All limits must be positive. Batch slots cannot exceed sampler count. Each sampler holds one slot at most until its sink returns.

1. Before preparation, select `with_metrics()` for counters and `with_logger(level, capacity)` for events on `TransportOptions`. Enable channel metrics separately with `ChannelOptions::with_metrics()`.
2. Call `worker.register()` once per scheduler. Before `owner.start()`, call `sampler.add_transport(transport.metrics(), transport.take_log_reader())` and `sampler.add_channel(channel.metrics())` for each monitored channel.
3. Call `sampler.tick(Instant::now())` locally from one interval with `MissedTickBehavior::Skip`. `Skipped` leaves readers untouched. Suspend ticks on `Idle` until new readers arrive. Keep serving if registration returns `Disabled` or `Full`, or the worker reports `Failure`.

Identify reports by `(sampler_id, registration_id)`. Each batch samples up to 32 channels and 32 transports, with up to 16 events per transport. `lost_entries` counts evicted events. Compute rates from two usable samples and the actual `sample_interval_ns`. For a final local sample, clone the metrics reader before registration. `End` captures gauges at teardown. `Detached` means the reader lost its owner before observing an end.

## Shutdown

Close connections while their schedulers can run. With Tokio timers enabled, await `sampler.finish(deadline)` for each sampler, then `worker.shutdown(later_deadline)`. Use separate `std::time::Instant` deadlines. `finish` counts remaining registrations, unread events and skipped ticks, including retries.

`shutdown` stops submissions and drains queued batches until its deadline. It reports sink errors and panics (`failures`), failed or abandoned batches (`discards`) and a still-running sink (`outstanding`). Neither call joins the thread or interrupts the sink. Set an I/O timeout on the sink itself.
