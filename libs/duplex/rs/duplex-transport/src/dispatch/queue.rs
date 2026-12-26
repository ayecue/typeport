mod cycle;
mod pressure;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use super::order::{DispatchOrder, FragmentMark};
use crate::hub::HubState;
use crate::keys::{EndpointId, TransportId, WorkToken};

#[derive(Default)]
pub(crate) struct DispatchQueue {
    queue: RefCell<VecDeque<(EndpointId, WorkToken)>>,
    order: DispatchOrder,
    in_hub_queue: Cell<bool>,
    reads_paused: Cell<bool>,
    waiting_for_capacity: Cell<bool>,
}

impl DispatchQueue {
    pub(crate) fn has_queued_work(&self) -> bool {
        !self.queue.borrow().is_empty() || !self.order.is_empty()
    }

    pub(crate) fn ready_count(&self) -> Result<usize, crate::Busy> {
        self.queue
            .try_borrow()
            .map(|queue| queue.len())
            .map_err(|_| crate::Busy)
    }

    pub(super) fn has_ready_work(&self) -> bool {
        !self.queue.borrow().is_empty()
    }

    pub(super) fn set_in_hub_queue(&self, in_queue: bool) {
        self.in_hub_queue.set(in_queue);
    }

    /// Reserve the notification's position until reassembly completes.
    pub(crate) fn reserve_fragment_mark(&self) -> FragmentMark {
        self.order.reserve_mark()
    }

    pub(crate) fn enqueue_at_mark(
        &self,
        mark: FragmentMark,
        endpoint: EndpointId,
        work: WorkToken,
        hub: &HubState,
        slot: TransportId,
        pause_reads: impl FnMut(),
    ) {
        if self.order.insert_at_mark(mark, endpoint, work) {
            return;
        }

        self.enqueue(endpoint, work, hub, slot, pause_reads);
    }

    pub(crate) fn release_fragment_mark(
        &self,
        mark: FragmentMark,
        hub: &HubState,
        slot: TransportId,
        mut pause_reads: impl FnMut(),
    ) {
        let ready = self.order.release_mark(mark);

        for (endpoint, work) in ready {
            self.push_work(endpoint, work, hub, slot, &mut pause_reads);
        }
    }

    pub(crate) fn enqueue(
        &self,
        endpoint: EndpointId,
        work: WorkToken,
        hub: &HubState,
        slot: TransportId,
        mut pause_reads: impl FnMut(),
    ) {
        if self.order.append_if_busy(endpoint, work) {
            return;
        }

        self.push_work(endpoint, work, hub, slot, &mut pause_reads);
    }

    fn push_work(
        &self,
        endpoint: EndpointId,
        work: WorkToken,
        hub: &HubState,
        slot: TransportId,
        pause_reads: &mut impl FnMut(),
    ) {
        let queue_len = {
            let mut queue = self.queue.borrow_mut();

            queue.push_back((endpoint, work));

            queue.len()
        };

        self.check_pressure(queue_len, hub, slot, pause_reads);

        let joins = !self.in_hub_queue.replace(true);

        hub.enqueue(slot, joins);
    }

    pub(crate) fn clear(&self, hub: &HubState) {
        self.waiting_for_capacity.set(false);

        let count = std::mem::take(&mut *self.queue.borrow_mut()).len();

        self.order.clear();

        hub.release(count);
    }
}
