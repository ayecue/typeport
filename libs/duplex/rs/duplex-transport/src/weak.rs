use std::rc::Weak;

use typecast_stream::Record;

use crate::Transport;
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::state::TransportState;

pub struct WeakTransport<D: Driver>(Weak<TransportState<D>>);

impl<D: Driver> WeakTransport<D> {
    pub(super) fn new(state: Weak<TransportState<D>>) -> Self {
        Self(state)
    }

    pub fn complete_write(&self, sequence: u64) {
        if let Some(state) = self.0.upgrade()
            && state.reason().is_none()
        {
            state.complete_write(sequence);
        }
    }

    pub fn resume_writes(&self) {
        if let Some(state) = self.0.upgrade()
            && state.reason().is_none()
        {
            state.resume_writes();
        }
    }

    #[must_use]
    pub fn upgrade(&self) -> Option<Transport<D>> {
        self.0.upgrade().map(Transport::from_state)
    }

    pub fn receive(&self, batch: impl Into<Record>) {
        if let Some(transport) = self.0.upgrade()
            && transport.reason().is_none()
        {
            transport.receive(batch.into());
        }
    }

    /// Ends a tracked submission with `ConnectionLoss` during `submit` or while pending.
    /// Stale sequences and any subsequent return value from `submit` are ignored.
    /// Only `FailureCategory::Write` counts as a failed write. Use `Flush` for a failed
    /// flush and [`Self::handle_disconnect`] for a peer disconnect.
    pub fn fail_write(&self, sequence: u64, failure: crate::FailureCategory) {
        if let Some(state) = self.0.upgrade() {
            state.fail_write(sequence, failure);
        }
    }

    pub fn handle_failure(&self, reason: ErrorCode, failure: crate::FailureCategory) {
        if let Some(state) = self.0.upgrade() {
            state.finish(reason, Some(failure));
        }
    }

    /// Handles a clean end of the input, after its last complete record. Channels whose peer sent Close finish
    /// earlier deliveries on normal dispatch turns, then the driver's `handle_end` runs. Any other disconnect
    /// interrupts them.
    pub fn handle_end_of_stream(&self) {
        if let Some(state) = self.0.upgrade() {
            state.handle_end_of_stream();
        }
    }

    pub fn handle_disconnect(&self) {
        if let Some(transport) = self.0.upgrade() {
            transport.handle_disconnect();
        }
    }

    pub fn handle_disconnect_with_reason(&self, reason: ErrorCode) {
        if let Some(transport) = self.0.upgrade() {
            transport.end(reason);
        }
    }
}

impl<D: Driver> Clone for WeakTransport<D> {
    fn clone(&self) -> Self {
        Self(Weak::clone(&self.0))
    }
}
