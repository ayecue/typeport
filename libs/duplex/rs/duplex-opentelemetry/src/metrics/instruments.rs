use duplex_core::Role;
use duplex_metrics_channel::ChannelMetrics;
use duplex_metrics_transport::TransportMetrics;
use opentelemetry::metrics::{Counter, Meter};

use super::gauge::Gauge;
use crate::{Attribute, SCOPE};

struct Count<S> {
    counter: Counter<u64>,
    value: fn(&S) -> Option<u64>,
}

pub(super) struct InstrumentSet<S> {
    counts: Vec<Count<S>>,
    gauges: Vec<Gauge<S>>,
}

impl<S> InstrumentSet<S> {
    pub(super) fn record(
        &mut self,
        sample: &S,
        previous: Option<&S>,
        role: Option<Role>,
        is_live: bool,
    ) {
        let attribute = role.map(Attribute::role);

        for Count { counter, value } in &self.counts {
            if let Some(current) = value(sample) {
                let baseline = previous.and_then(value).unwrap_or_default();

                counter.add(current.saturating_sub(baseline), attribute.as_slice());
            }
        }

        if is_live {
            for gauge in &mut self.gauges {
                gauge.accumulate(sample, role);
            }
        }
    }

    pub(super) fn publish(&mut self) {
        for gauge in &mut self.gauges {
            gauge.publish();
        }
    }
}

impl InstrumentSet<TransportMetrics> {
    pub(super) fn create_transport(meter: &Meter) -> Self {
        let count = |field: &str, unit, value: fn(&TransportMetrics) -> Option<u64>| Count {
            counter: meter
                .u64_counter(format!("{SCOPE}.transport.{field}"))
                .with_unit(unit)
                .build(),
            value,
        };
        let gauge = |field: &str, unit, value: fn(&TransportMetrics) -> Option<usize>| {
            Gauge::new(meter, format!("{SCOPE}.transport.{field}"), unit, value)
        };

        Self {
            counts: vec![
                count("records_received", "1", |s| Some(s.records_received)),
                count("bytes_received", "By", |s| Some(s.bytes_received)),
                count("records_submitted", "1", |s| Some(s.records_submitted)),
                count("bytes_submitted", "By", |s| Some(s.bytes_submitted)),
                count("records_completed", "1", |s| s.records_completed),
                count("submission_failures", "1", |s| s.submission_failures),
                count("invalid_batches", "1", |s| Some(s.invalid_batches)),
                count("malformed_slices", "1", |s| Some(s.malformed_slices)),
                count("unrouted_slices", "1", |s| Some(s.unrouted_slices)),
                count("capacity_requests", "1", |s| Some(s.capacity_requests)),
                count("read_pauses", "1", |s| Some(s.read_pauses)),
            ],
            gauges: vec![
                gauge("ordered_bytes", "By", |s| s.gauges?.ordered_bytes.ok()),
                gauge("reserved_bytes", "By", |s| Some(s.gauges?.reserved_bytes)),
                gauge("pending_strategy_bytes", "By", |s| {
                    s.gauges?.strategy_bytes.ok()
                }),
                gauge("driver_bytes_last_observed", "By", |s| {
                    s.driver_bytes_last_observed
                }),
                gauge("submitted_record_pending", "1", |s| {
                    Some(usize::from(s.gauges?.submission_pending))
                }),
                gauge("waiting_for_capacity", "1", |s| {
                    Some(usize::from(s.gauges?.waiting_for_capacity))
                }),
                gauge("read_pause_active", "1", |s| {
                    Some(usize::from(s.gauges?.reads_paused))
                }),
                gauge("ready_dispatch_work", "1", |s| {
                    s.gauges?.ready_dispatch.ok()
                }),
                gauge("attached_channels", "1", |s| {
                    s.gauges?.attached_channels.ok()
                }),
            ],
        }
    }
}

impl InstrumentSet<ChannelMetrics> {
    pub(super) fn create_channel(meter: &Meter) -> Self {
        let count = |field: &str, value: fn(&ChannelMetrics) -> Option<u64>| Count {
            counter: meter
                .u64_counter(format!("{SCOPE}.channel.{field}"))
                .with_unit("1")
                .build(),
            value,
        };
        let gauge = |field: &str, value: fn(&ChannelMetrics) -> Option<usize>| {
            Gauge::new(meter, format!("{SCOPE}.channel.{field}"), "1", value)
        };

        Self {
            counts: vec![
                count("sessions_started", |s| Some(s.sessions_started)),
                count("sessions_ended", |s| Some(s.sessions_ended)),
                count("overload_returns", |s| Some(s.overload_returns)),
                count("overload_closes", |s| Some(s.overload_closes)),
                count("invalid_notifications", |s| Some(s.invalid_notifications)),
            ],
            gauges: vec![
                gauge("preconnection_messages", |s| {
                    s.gauges?.preconnection_messages.ok()
                }),
                gauge("outbound_requests", |s| s.gauges?.outbound_requests.ok()),
                gauge("inbound_requests", |s| s.gauges?.inbound_requests.ok()),
                gauge("waiting_for_credit", |s| s.gauges?.awaiting_credit?.ok()),
            ],
        }
    }
}
