use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Unbounded};
use std::task::Waker;

use crate::keys::EntryId;

#[derive(Default)]
pub(in crate::channel) struct ChannelCapacity {
    waiting_for_capacity: Cell<bool>,
    write_wakers: RefCell<BTreeMap<EntryId, Waker>>,
    last_writer: Cell<Option<EntryId>>,
    deferred_responses: RefCell<BTreeMap<EntryId, Box<dyn FnOnce()>>>,
}

impl ChannelCapacity {
    pub(in crate::channel) fn has_deferred_responses(&self) -> bool {
        !self.deferred_responses.borrow().is_empty()
    }

    pub(in crate::channel) fn has_write_wakers(&self) -> bool {
        !self.write_wakers.borrow().is_empty()
    }

    pub(in crate::channel) fn request_capacity(&self) {
        self.waiting_for_capacity.set(true);
    }

    pub(in crate::channel) fn take_capacity_request(&self) -> bool {
        self.waiting_for_capacity.replace(false)
    }

    pub(in crate::channel) fn clear_capacity_request(&self) {
        self.waiting_for_capacity.set(false);
    }

    pub(in crate::channel) fn register_waker(&self, id: EntryId, waker: Waker) {
        self.write_wakers.borrow_mut().insert(id, waker);
    }

    pub(in crate::channel) fn remove_waker(&self, id: EntryId) -> Option<Waker> {
        self.write_wakers.borrow_mut().remove(&id)
    }

    pub(in crate::channel) fn next_writer(&self) -> Option<(EntryId, Waker)> {
        let mut writers = self.write_wakers.borrow_mut();
        let start = self.last_writer.get().map_or(Unbounded, Excluded);
        let (&id, _) = writers
            .range((start, Unbounded))
            .next()
            .or_else(|| writers.first_key_value())?;

        self.last_writer.set(Some(id));

        writers.remove_entry(&id)
    }

    pub(in crate::channel) fn take_all_wakers(&self) -> BTreeMap<EntryId, Waker> {
        self.write_wakers.take()
    }

    pub(in crate::channel) fn insert_deferred_response(
        &self,
        id: EntryId,
        write: Box<dyn FnOnce()>,
    ) {
        self.deferred_responses.borrow_mut().insert(id, write);
    }

    pub(in crate::channel) fn remove_deferred_response(
        &self,
        id: EntryId,
    ) -> Option<Box<dyn FnOnce()>> {
        self.deferred_responses.borrow_mut().remove(&id)
    }

    pub(in crate::channel) fn pop_deferred_response(&self) -> Option<(EntryId, Box<dyn FnOnce()>)> {
        self.deferred_responses.borrow_mut().pop_first()
    }

    pub(in crate::channel) fn take_all_deferred_responses(
        &self,
    ) -> BTreeMap<EntryId, Box<dyn FnOnce()>> {
        self.deferred_responses.take()
    }
}
