use std::cell::RefCell;

use super::views::StoreData;
use super::{DeadlineView, Entry, HandleView, StreamView};
use crate::keys::EntryId;

#[derive(Default)]
pub(crate) struct ExchangeStore {
    pub(super) inner: RefCell<StoreData>,
}

impl ExchangeStore {
    pub(crate) fn sample(&self, gauges: &mut crate::ChannelOccupancy) {
        let Ok(store) = self.inner.try_borrow() else {
            return;
        };

        gauges.preconnection_messages = Ok(store.message_queue.count());
        gauges.outbound_requests = Ok(store.ids.outbound_count());
        gauges.inbound_requests = Ok(store.ids.inbound_count());
        if let Some(waiting) = &mut gauges.waiting_for_credit {
            *waiting = Ok(store
                .slots
                .values()
                .filter(|entry| entry.awaits_output_credit())
                .count());
        }
    }

    pub(crate) fn deadlines(&self) -> DeadlineView<'_> {
        DeadlineView::new(&self.inner)
    }

    pub(crate) fn streams(&self) -> StreamView<'_> {
        StreamView::new(&self.inner)
    }

    pub(crate) fn handles(&self) -> HandleView<'_> {
        HandleView::new(&self.inner)
    }

    pub(crate) fn queue_len(&self) -> usize {
        self.inner.borrow().message_queue.count()
    }

    pub(crate) fn outbound_count(&self) -> usize {
        self.inner.borrow().ids.outbound_count()
    }

    pub(crate) fn release_input_slot(&self) {
        self.inner.borrow_mut().input_budget.release_input_slot();
    }

    pub(crate) fn find_inbound_id(&self, exchange_id: u32) -> Option<EntryId> {
        self.inner.borrow().ids.find_inbound(exchange_id)
    }

    pub(crate) fn find_response_target(&self, exchange_id: u32) -> Option<EntryId> {
        self.inner.borrow().find_response_target(exchange_id)
    }

    pub(crate) fn is_ready_unary(&self, id: EntryId) -> bool {
        self.inner
            .borrow()
            .slots
            .get(id)
            .is_some_and(Entry::is_ready_unary)
    }
}

#[cfg(test)]
#[path = "tests/registry.rs"]
mod tests;
