use std::cell::RefCell;

use super::RecordSubmission;
use super::record::State;
use crate::definition::{ErrorCode, Role};
use crate::endpoint::EndpointTable;
use crate::keys::EndpointId;
use crate::lifecycle::Teardown;
use crate::output::ordered::OrderedStorage;

impl RecordSubmission {
    pub(in crate::output) fn matches_sequence(&self, sequence: u64) -> bool {
        self.sequence.get() == sequence && self.is_in_flight()
    }

    pub(in crate::output) fn accept_completion(&self, sequence: u64) -> Result<bool, ErrorCode> {
        if sequence != self.sequence.get() {
            return Ok(false);
        }

        match self.state.get() {
            State::Idle => Ok(false),
            State::Send => Err(ErrorCode::ConnectionLoss),
            State::Pending => {
                self.state.set(State::Idle);

                Ok(true)
            }
        }
    }

    pub(in crate::output) fn track_write(
        &self,
        id: EndpointId,
        role: Role,
        channel: u32,
        storage: &RefCell<OrderedStorage>,
        endpoints: &EndpointTable,
        on_complete: impl FnOnce(),
    ) {
        self.register_receipt(id, role, channel);
        if !self.is_in_flight() {
            let mut teardown = Teardown::default();

            self.complete(storage, endpoints, &mut teardown);
            teardown.run(on_complete);
            teardown.finish();
        }
    }
}
