use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::receipt::Receipt;
use crate::keys::EndpointId;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Idle,
    Submitting,
    Pending,
}

#[derive(Default)]
pub(in crate::output) struct RecordSubmission {
    pub(super) state: Cell<State>,
    pub(super) sequence: Cell<u64>,
    pub(super) receipts: RefCell<BTreeMap<EndpointId, Receipt>>,
}

impl RecordSubmission {
    pub(in crate::output) fn is_in_flight(&self) -> bool {
        self.state.get() != State::Idle
    }

    pub(in crate::output) fn clear(&self) {
        self.state.set(State::Idle);
        self.receipts.borrow_mut().clear();
    }
}
