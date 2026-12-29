//! One local sampler per scheduler, one native worker for the application.
//! Run with `cargo run -p duplex-provider-driver-stream --example export`.
//!
//! The worker writes to stderr in this example. An application using `tracing` can
//! supply its own sink in `ExportWorker::start` and map the detached events there:
//! ```ignore
//! for report in &batch.transports {
//!     for event in &report.events {
//!         match event.level() {
//!             LogLevel::Warning => tracing::warn!(sampler = batch.sampler_id, registration = report.registration_id, ?event),
//!             LogLevel::Information => tracing::info!(sampler = batch.sampler_id, registration = report.registration_id, ?event),
//!         }
//!     }
//! }
//! ```
mod batch;
mod priority;
mod sampler;
#[cfg(test)]
mod tests;
mod worker;

use std::io::{self, Write};
use std::time::{Duration, Instant};

use duplex_channel::ChannelOptions;
use duplex_event_log::{EventLogExt, EventLogOptions, LogLevel};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_provider_driver_stream::ProviderStream;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_transport::TransportOptions;
use tokio::task::LocalSet;
use tokio::time::{self, MissedTickBehavior};
use worker::ExportWorker;

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let worker = ExportWorker::start(4, 2, 128, priority::Priority::lower, |batch| {
        batch.write(&mut io::stderr().lock())
    });
    let report = LocalSet::new()
        .run_until(async {
            let options = TransportOptions::new()
                .with_metrics()
                .with_logger(LogLevel::Warning, 64)
                .unwrap();
            let (stream, peer) = tokio::io::duplex(8192);
            let (reader, writer) = tokio::io::split(stream);
            let owner = ProviderStream::prepare(reader, writer, options);
            let transport = owner.transport();
            let channel = duplex_provider::Provider::<Calculator, _>::new(
                transport,
                ChannelOptions::without_health_checks().with_metrics(),
            )
            .listen()
            .unwrap();
            let registration = worker
                .as_ref()
                .map_err(|_| worker::Status::Failure)
                .and_then(ExportWorker::register)
                .and_then(|mut sampler| {
                    sampler.add_transport(transport.metrics(), transport.take_log_reader())?;
                    sampler.add_channel(channel.metrics())?;

                    Ok(sampler)
                });
            let transport = owner.start().expect("start the monitored stream");

            tokio::task::spawn_local(async move {
                time::sleep(Duration::from_millis(1100)).await;
                drop(peer);
            });

            let mut sampler = match registration {
                Ok(sampler) => sampler,
                Err(status) => {
                    transport.driver().await_disconnect().await;

                    return Err(status);
                }
            };
            let period = Duration::from_secs(1);
            let mut ticks = time::interval_at(time::Instant::now() + period, period);

            ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    () = transport.driver().await_disconnect() => break,
                    _ = ticks.tick() => {
                        if matches!(
                            sampler.tick(Instant::now()),
                            worker::Status::Failure | worker::Status::Idle
                        ) {
                            transport.driver().await_disconnect().await;
                            break;
                        }
                    }
                }
            }

            Ok(sampler
                .finish(Instant::now() + Duration::from_millis(100))
                .await)
        })
        .await;
    let status = worker?
        .shutdown(Instant::now() + Duration::from_millis(200))
        .await;

    match report {
        Ok(report) => writeln!(
            io::stdout(),
            "remaining registrations: {}, unread events: {}, skipped ticks: {}",
            report.remaining_registrations,
            report.unread_events,
            report.skipped_ticks
        )?,
        Err(status) => writeln!(io::stdout(), "export registration: {status:?}")?,
    }

    writeln!(
        io::stdout(),
        "failed: {}, discarded: {}, outstanding: {}",
        status.failures,
        status.discards,
        status.outstanding
    )
}
