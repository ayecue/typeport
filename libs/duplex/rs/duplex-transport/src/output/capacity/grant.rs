use std::cell::Cell;

use crate::keys::{EndpointId, WriteWaiterKey};

#[derive(Default)]
pub(super) struct WriteGrantState {
    grant: Cell<Option<(EndpointId, WriteWaiterKey)>>,
    next_endpoint: Cell<usize>,
    turn_counter: Cell<u64>,
    turn: Cell<Option<u64>>,
}

impl WriteGrantState {
    pub(super) fn is_granted(&self) -> bool {
        self.grant.get().is_some()
    }

    pub(super) fn grant(&self, endpoint: EndpointId, key: WriteWaiterKey) {
        if !self.is_granted() {
            self.grant.set(Some((endpoint, key)));
            self.consume_turn();
        }
    }

    pub(super) fn release(&self, endpoint: EndpointId, key: Option<WriteWaiterKey>) -> bool {
        if self
            .grant
            .get()
            .is_some_and(|(owner, waiter)| owner == endpoint && key.is_none_or(|k| k == waiter))
        {
            self.grant.take();

            return true;
        }

        false
    }

    pub(super) fn clear(&self) {
        self.grant.take();
    }

    pub(super) fn consume_turn(&self) {
        self.turn_counter.update(|count| count.wrapping_add(1));
    }

    pub(super) fn is_in_turn(&self) -> bool {
        self.turn.get().is_some()
    }

    /// An endpoint writes at most once in its turn. Outside a turn any writer may proceed.
    pub(super) fn permits_write(&self) -> bool {
        self.turn
            .get()
            .is_none_or(|start| start == self.turn_counter.get())
    }

    pub(super) fn next_endpoint(&self) -> usize {
        self.next_endpoint.get()
    }

    pub(super) fn set_next_endpoint(&self, index: usize) {
        self.next_endpoint.set(index);
    }

    /// Advances past the endpoint only if it wrote. `resume` must not unwind.
    pub(super) fn run_turn(&self, index: usize, resume: impl FnOnce()) {
        let before = self.turn_counter.get();

        self.turn.set(Some(before));
        resume();
        self.turn.take();
        if before != self.turn_counter.get() {
            self.next_endpoint.set(index + 1);
        }
    }
}
