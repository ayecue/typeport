use duplex_transport::Error;

use crate::exchange::store::{Entry, ExchangeStore, Flow, QueuedMessage};
use crate::keys::EntryId;

impl ExchangeStore {
    pub(crate) fn enqueue_notification(&self, type_id: u32, message: QueuedMessage) {
        let mut store = self.inner.borrow_mut();
        let entry = Entry::new(type_id, Flow::Notification(message), None);
        let id = store.slots.insert(entry);

        store.message_queue.push(id);
    }

    pub(crate) fn insert_outbound(
        &self,
        pending_limit: usize,
        mut entry: Entry,
        queue: bool,
    ) -> Option<(EntryId, u32)> {
        let mut store = self.inner.borrow_mut();

        if !store.ids.can_reserve_outbound(pending_limit) {
            return None;
        }

        let exchange_id = store.ids.allocate_outbound();

        entry.set_exchange_id(exchange_id);

        let id = store.slots.insert(entry);

        store.ids.insert_outbound(exchange_id, id);

        if queue {
            store.message_queue.push(id);
        }

        Some((id, exchange_id))
    }

    pub(crate) fn retire_failed_outbound(&self, id: EntryId) {
        let mut store = self.inner.borrow_mut();

        store.release_from_outbound(id);
        store.slots.remove(id);
    }

    pub(crate) fn dequeue_message(&self) -> Option<(EntryId, u32, Option<u32>, QueuedMessage)> {
        let mut store = self.inner.borrow_mut();

        while let Some(id) = store.message_queue.pop() {
            if let Some((type_id, exchange_id, message)) = store.take_pending_body(id) {
                store.message_queue.decrement();

                return Some((id, type_id, exchange_id, message));
            }
        }

        None
    }

    pub(crate) fn fail_dequeued_outbound(&self, id: EntryId, error: &Error) {
        let wakeups = {
            let mut store = self.inner.borrow_mut();

            store.release_from_outbound(id);

            let wakeups = store
                .slots
                .get_mut(id)
                .map(|entry| entry.settlement().fail_stream_and_emit(error, false));

            store.try_remove(id);

            wakeups
        };

        if let Some(wakeups) = wakeups {
            wakeups.wake();
        }
    }

    pub(crate) fn finish_dispatch(&self, id: EntryId) -> bool {
        let Some((reads, waker)) = self
            .inner
            .borrow_mut()
            .slots
            .get_mut(id)
            .and_then(Entry::finish_dispatch)
        else {
            return false;
        };

        if let Some(waker) = waker {
            waker.wake();
        }

        reads
    }
}
