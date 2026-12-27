use duplex_transport::{CompletionMode, TransportEnd, TransportGauges};

use super::counter::Counter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SampleState {
    #[default]
    Live,
    /// Gauges are frozen at entry to teardown.
    EndTransition,
    /// Counters are final; gauges still describe entry to teardown.
    End,
    Detached,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransportMetrics {
    pub state: SampleState,
    pub end_details: Option<TransportEnd>,
    pub gauges: Option<TransportGauges>,
    pub saturated: bool,
    pub records_received: u64,
    pub bytes_received: u64,
    pub records_submitted: u64,
    pub bytes_submitted: u64,
    pub records_completed: Option<u64>,
    pub submission_failures: Option<u64>,
    pub invalid_batches: u64,
    pub malformed_slices: u64,
    pub unrouted_slices: u64,
    pub capacity_requests: u64,
    pub read_pauses: u64,
    /// Last observation at a capacity or batch boundary. Item loops are not instrumented.
    /// Unavailable once detached, like the gauges.
    pub driver_bytes_last_observed: Option<usize>,
}

impl TransportMetrics {
    pub(crate) fn new(completion: CompletionMode, reports_write_failures: bool) -> Self {
        Self {
            records_completed: (completion == CompletionMode::Tracked).then_some(0),
            submission_failures: (completion == CompletionMode::Tracked && reports_write_failures)
                .then_some(0),
            ..Self::default()
        }
    }

    pub(crate) fn receive(&mut self, len: usize) {
        Counter::add(&mut self.records_received, 1, &mut self.saturated);
        Counter::add(&mut self.bytes_received, len as u64, &mut self.saturated);
    }

    pub(crate) fn submit(&mut self, len: usize) {
        Counter::add(&mut self.records_submitted, 1, &mut self.saturated);
        Counter::add(&mut self.bytes_submitted, len as u64, &mut self.saturated);
    }

    pub(crate) fn complete(&mut self) {
        if let Some(value) = &mut self.records_completed {
            Counter::add(value, 1, &mut self.saturated);
        }
    }

    pub(crate) fn fail(&mut self) {
        if let Some(value) = &mut self.submission_failures {
            Counter::add(value, 1, &mut self.saturated);
        }
    }

    pub(crate) fn reject_batch(&mut self) {
        Counter::add(&mut self.invalid_batches, 1, &mut self.saturated);
    }

    pub(crate) fn reject_slice(&mut self) {
        Counter::add(&mut self.malformed_slices, 1, &mut self.saturated);
    }

    pub(crate) fn skip_slice(&mut self) {
        Counter::add(&mut self.unrouted_slices, 1, &mut self.saturated);
    }

    pub(crate) fn request_capacity(&mut self) {
        Counter::add(&mut self.capacity_requests, 1, &mut self.saturated);
    }

    pub(crate) fn pause(&mut self) {
        Counter::add(&mut self.read_pauses, 1, &mut self.saturated);
    }
}

#[cfg(test)]
#[path = "tests/snapshot.rs"]
mod tests;
