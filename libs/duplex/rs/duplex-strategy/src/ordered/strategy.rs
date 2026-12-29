use super::{OrderedQueues, OutboxGrant};

/// Scheduling policy for ordered transport output.
///
/// An ordered strategy selects flush thresholds, route grouping, and per-route byte budgets.
/// The transport owns committed bytes and independently enforces ordering, fragmentation
/// continuity, and transport-wide capacity.
pub trait OrderedStrategy {
    fn target_bytes(&self) -> usize;

    fn flush_threshold(&self, pending_bytes: usize) -> usize;

    fn begin(&mut self, ready: &[usize], queues: &dyn OrderedQueues);

    fn plan(&mut self, queues: &dyn OrderedQueues, grants: &mut Vec<OutboxGrant>) -> bool;

    fn exclude(&mut self, outbox: usize);

    fn commit(&mut self, queues: &dyn OrderedQueues);

    fn reset(&mut self);
}
