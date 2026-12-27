#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::{Duration, Instant};

use duplex_event_log::LogEvent;
use duplex_metrics_channel::ChannelMetrics;
use duplex_metrics_transport::TransportMetrics;
use duplex_transport::TransportEnd;

pub struct TransportReport {
    pub registration_id: u64,
    pub sample_interval: Duration,
    pub metrics: Option<TransportMetrics>,
    pub end_details: Option<TransportEnd>,
    pub events: Vec<LogEvent>,
    pub lost_entries: u64,
    pub received_delta: Option<u64>,
}

pub struct ChannelReport {
    pub registration_id: u64,
    pub sample_interval: Duration,
    pub metrics: ChannelMetrics,
}

pub struct Batch {
    pub sampler_id: u64,
    pub sequence: u64,
    pub time: Instant,
    pub transports: Vec<TransportReport>,
    pub channels: Vec<ChannelReport>,
}

impl Batch {
    pub fn write(&self, sink: &mut impl Write) -> io::Result<()> {
        writeln!(
            sink,
            "sampler_id={} group={} sampled={:?}",
            self.sampler_id, self.sequence, self.time
        )?;
        for report in &self.transports {
            let rate = report.received_delta.and_then(|delta| {
                let nanos = report.sample_interval.as_nanos();

                (u128::from(delta) * 1_000_000_000).checked_div(nanos)
            });

            writeln!(
                sink,
                "transport_registration={} sample_interval_ns={} received_per_second={rate:?} metrics={:?} end_details={:?} lost={}",
                report.registration_id,
                report.sample_interval.as_nanos(),
                report.metrics,
                report.end_details,
                report.lost_entries
            )?;
            for event in &report.events {
                writeln!(sink, "{:?} {event:?}", event.level())?;
            }
        }

        for report in &self.channels {
            writeln!(
                sink,
                "channel_registration={} sample_interval_ns={} metrics={:?}",
                report.registration_id,
                report.sample_interval.as_nanos(),
                report.metrics
            )?;
        }

        sink.flush()
    }
}
