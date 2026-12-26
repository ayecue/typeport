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

    pub(crate) fn recheck_due_entry(
        self,
        id: EntryId,
        now: Duration,
        find_timeout: impl FnOnce(u32) -> Option<Duration>,
    ) -> bool {
        let mut store = self.inner.borrow_mut();
        let Some(entry) = store.slots.get_mut(id) else {
            return false;
        };
        let waits = entry.awaits_output_credit();

        if waits && let Some(timeout) = find_timeout(entry.type_id()) {
            entry.set_deadline(now + timeout);
        }

        !waits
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
