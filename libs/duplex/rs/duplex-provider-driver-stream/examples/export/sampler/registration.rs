use std::time::Instant;

use duplex_event_log::LogReader;
use duplex_metrics_transport::{MetricsReader, SampleState};

use super::super::batch::TransportReport;

pub(super) struct Registration {
    id: u64,
    time: Instant,
    previous: Option<u64>,
    metrics: Option<MetricsReader>,
    events: Option<LogReader>,
}

impl Registration {
    pub fn new(id: u64, metrics: Option<MetricsReader>, events: Option<LogReader>) -> Self {
        Self {
            id,
            time: Instant::now(),
            previous: None,
            metrics,
            events,
        }
    }

    pub fn unread(&self) -> usize {
        self.events.as_ref().map_or(0, LogReader::unread_events)
    }

    pub fn capture(&mut self, now: Instant) -> (TransportReport, bool) {
        let sample_interval = now.saturating_duration_since(self.time);

        self.time = now;

        let metrics = self.metrics.as_ref().map(MetricsReader::read);
        let received = metrics
            .filter(|sample| !sample.saturated)
            .map(|sample| sample.records_received);
        let received_delta = received
            .zip(self.previous)
            .and_then(|(current, previous)| current.checked_sub(previous));

        self.previous = received;

        let events = self
            .events
            .as_mut()
            .map_or_else(Vec::new, |reader| reader.read(16));
        let lost = self.events.as_ref().map_or(0, LogReader::lost_events);
        let end_details = self
            .events
            .as_ref()
            .and_then(LogReader::end_details)
            .or_else(|| metrics.and_then(|sample| sample.end_details));
        let finished = metrics.is_none_or(|sample| {
            matches!(sample.state, SampleState::Ended | SampleState::Detached)
        }) && self.events.as_ref().is_none_or(LogReader::is_finished)
            && self.unread() == 0;

        (
            TransportReport {
                registration_id: self.id,
                sample_interval,
                metrics,
                end_details,
                events,
                lost,
                received_delta,
            },
            finished,
        )
    }
}
