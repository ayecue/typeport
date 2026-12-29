use std::rc::Rc;

use super::{DispatchDecision, Inbound, WorkToken};
use crate::definition::ErrorCode;

pub trait Endpoint {
    fn start(&self) {}

    fn is_routable(&self) -> bool {
        true
    }

    fn receive(self: Rc<Self>, inbound: Inbound<'_>);
    fn requires_grouped_slices(&self) -> bool {
        false
    }

    fn receive_slices(self: Rc<Self>, _slices: &[Inbound<'_>]) {
        unreachable!()
    }

    fn prepare_dispatch(&self, _work: &WorkToken, _reads_paused: bool) -> DispatchDecision {
        DispatchDecision::Proceed
    }

    fn process(&self, _work: WorkToken) {}
    fn reject(&self, _work: WorkToken) {
        unreachable!()
    }

    fn resume_writes(&self) {}
    fn complete_write(&self) {}
    fn has_pending_output(&self) -> bool {
        false
    }

    fn batch_size(&self) -> usize {
        0
    }

    fn needs_capacity(&self) -> bool {
        self.has_pending_output()
    }

    /// Whether the peer's Close waits for earlier deliveries.
    fn has_pending_close(&self) -> bool {
        false
    }

    fn handle_disconnect(&self, reason: ErrorCode);
    fn close(&self, reason: ErrorCode);
}
