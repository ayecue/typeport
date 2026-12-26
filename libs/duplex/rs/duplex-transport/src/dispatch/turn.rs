use super::DispatchQueue;
use crate::hub::HubState;
use crate::keys::TransportId;

pub(super) struct Turn<'a> {
    queue: &'a DispatchQueue,
    hub: &'a HubState,
    slot: TransportId,
    count: usize,
    is_complete: bool,
}

impl<'a> Turn<'a> {
    pub(super) fn new(queue: &'a DispatchQueue, hub: &'a HubState, slot: TransportId) -> Self {
        Self {
            queue,
            hub,
            slot,
            count: 0,
            is_complete: false,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn record(&mut self) {
        self.count += 1;
    }

    pub(super) fn finish(mut self) -> usize {
        self.is_complete = true;

        self.count
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if self.is_complete {
            return;
        }

        let has_next = self.queue.has_ready_work();

        self.hub.release(self.count);
        self.queue.set_in_hub_queue(has_next);
        if has_next {
            self.hub.requeue(self.slot);
        }
    }
}
