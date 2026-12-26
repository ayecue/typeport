use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use super::FragmentMark;
use super::entry::OrderedEntry;
use crate::keys::{EndpointId, WorkToken};

#[derive(Default)]
pub(in crate::dispatch) struct DispatchOrder {
    entries: RefCell<VecDeque<OrderedEntry>>,
    next_mark: Cell<u64>,
}

impl DispatchOrder {
    pub(in crate::dispatch) fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    pub(in crate::dispatch) fn reserve_mark(&self) -> FragmentMark {
        let id = self.next_mark.get();

        self.next_mark.set(id.wrapping_add(1));

        let mark = FragmentMark::new(id);

        self.entries
            .borrow_mut()
            .push_back(OrderedEntry::Mark(mark));

        mark
    }

    pub(in crate::dispatch) fn insert_at_mark(
        &self,
        mark: FragmentMark,
        endpoint: EndpointId,
        work: WorkToken,
    ) -> bool {
        let mut entries = self.entries.borrow_mut();
        let Some(index) = entries
            .iter()
            .position(|entry| matches!(entry, OrderedEntry::Mark(existing) if *existing == mark))
        else {
            return false;
        };

        entries.insert(index, OrderedEntry::Work(endpoint, work));

        true
    }

    pub(in crate::dispatch) fn append_if_busy(
        &self,
        endpoint: EndpointId,
        work: WorkToken,
    ) -> bool {
        let mut entries = self.entries.borrow_mut();

        if entries.is_empty() {
            return false;
        }

        entries.push_back(OrderedEntry::Work(endpoint, work));

        true
    }

    pub(in crate::dispatch) fn release_mark(
        &self,
        mark: FragmentMark,
    ) -> Vec<(EndpointId, WorkToken)> {
        let mut entries = self.entries.borrow_mut();
        let Some(index) = entries
            .iter()
            .position(|entry| matches!(entry, OrderedEntry::Mark(existing) if *existing == mark))
        else {
            return Vec::new();
        };

        entries.remove(index);

        let count = entries
            .iter()
            .position(|entry| matches!(entry, OrderedEntry::Mark(_)))
            .unwrap_or(entries.len());

        entries
            .drain(..count)
            .filter_map(|entry| match entry {
                OrderedEntry::Work(endpoint, work) => Some((endpoint, work)),
                OrderedEntry::Mark(_) => None,
            })
            .collect()
    }

    pub(in crate::dispatch) fn clear(&self) {
        self.entries.borrow_mut().clear();
    }
}
