use super::Bundle;

/// Read-only route metadata exposed by the transport to ordered strategies.
///
/// Strategies never access committed frame bytes, internal run queues, or buffer offsets.
pub trait OrderedQueues {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn front_bundle(&self, outbox: usize) -> Option<Bundle>;

    fn single_bundle(&self, outbox: usize) -> Option<Bundle>;

    fn visit_bundles(&self, outbox: usize, visit: &mut dyn FnMut(Bundle) -> bool);

    fn pending_bytes(&self, outbox: usize) -> usize;

    fn is_fragmenting(&self, outbox: usize) -> bool;
}
