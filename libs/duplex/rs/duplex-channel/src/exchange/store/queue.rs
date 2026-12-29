use std::collections::VecDeque;

use crate::keys::EntryId;

#[derive(Default)]
pub(super) struct MessageQueue {
    queue: VecDeque<EntryId>,
    count: usize,
}

impl MessageQueue {
    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn push(&mut self, id: EntryId) {
        self.queue.push_back(id);
        self.count += 1;
    }

    pub(super) fn decrement(&mut self) {
        self.count = self.count.saturating_sub(1);
    }

    pub(super) fn pop(&mut self) -> Option<EntryId> {
        self.queue.pop_front()
    }

    pub(super) fn clear(&mut self) {
        self.queue.clear();
        self.count = 0;
    }
}
