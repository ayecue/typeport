use std::cell::RefCell;
use std::time::Duration;

use super::StoreData;
use crate::exchange::store::entry::Entry;
use crate::keys::EntryId;

#[derive(Clone, Copy)]
pub(crate) struct DeadlineView<'a> {
    inner: &'a RefCell<StoreData>,
}

impl<'a> DeadlineView<'a> {
    pub(in crate::exchange::store) fn new(inner: &'a RefCell<StoreData>) -> Self {
        Self { inner }
    }

    pub(crate) fn collect_due(self, now: Duration) -> Vec<EntryId> {
        let store = self.inner.borrow();

        store
            .ids
            .inbound_ids()
            .filter(|&id| {
                store
                    .slots
                    .get(id)
                    .and_then(Entry::deadline)
                    .is_some_and(|deadline| deadline <= now)
            })
            .collect()
    }

    pub(crate) fn is_due(self, id: EntryId, now: Duration) -> bool {
        self.inner
            .borrow()
            .slots
            .get(id)
            .and_then(Entry::deadline)
            .is_some_and(|at| at <= now)
    }

    pub(crate) fn pause_timeout(
        self,
        id: EntryId,
        current_time: impl FnOnce() -> Option<Duration>,
    ) {
        // Reading the driver clock can cancel the exchange or grant credit.
        if self
            .inner
            .borrow()
            .slots
            .get(id)
            .and_then(Entry::deadline)
            .is_none()
        {
            return;
        }

        if let Some(now) = current_time()
            && let Some(entry) = self.inner.borrow_mut().slots.get_mut(id)
        {
            entry.pause_timeout(now);
        }
    }

    pub(crate) fn resume_timeout(
        self,
        id: EntryId,
        current_time: impl FnOnce() -> Option<Duration>,
    ) -> Option<Duration> {
        self.inner.borrow().slots.get(id)?.timeout_budget()?;

        let now = current_time()?;

        self.inner
            .borrow_mut()
            .slots
            .get_mut(id)?
            .resume_timeout(now)
    }

    pub(crate) fn next_deadline(self) -> Option<Duration> {
        let store = self.inner.borrow();

        store
            .ids
            .inbound_ids()
            .filter_map(|id| store.slots.get(id)?.deadline())
            .min()
    }
}
