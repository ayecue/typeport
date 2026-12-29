use std::cell::RefCell;

pub(in crate::output) use duplex_strategy::MAX_BUFFERED_BYTES;

use super::OrderedStorage;

impl OrderedStorage {
    pub(in crate::output) fn byte_counts(
        storage: &RefCell<Self>,
    ) -> Result<(usize, usize), crate::Busy> {
        let batch = storage.try_borrow().map_err(|_| crate::Busy)?;

        Ok((batch.pending_bytes(), batch.strategy_bytes()))
    }

    pub(in crate::output) fn strategy_bytes(&self) -> usize {
        self.reserved_bytes
    }

    pub(in crate::output) fn pending_bytes(&self) -> usize {
        self.pending_bytes
    }

    pub(in crate::output) fn has_capacity(&self, queued_bytes: usize) -> bool {
        self.storage_bytes().saturating_add(queued_bytes) < MAX_BUFFERED_BYTES
    }

    fn storage_bytes(&self) -> usize {
        self.pending_bytes + self.reserved_bytes
    }

    pub(in crate::output) fn update_delivery(&mut self, bytes: usize, ready: bool) -> bool {
        let released = self.reserved_bytes > bytes || (self.eligible && !ready);

        self.reserved_bytes = bytes;
        self.eligible = ready;

        released
    }

    // A manual strategy can block a reservation indefinitely. A batch that needs
    // the empty-output exception must allow other writers a turn until both the
    // ordered output and the driver are empty.
    pub(in crate::output) fn reservation_limit(&self, queued_bytes: usize) -> usize {
        if self.reserved_bytes == 0 || (self.pending_bytes == 0 && queued_bytes == 0) {
            usize::MAX
        } else {
            MAX_BUFFERED_BYTES.saturating_sub(self.reserved_bytes)
        }
    }

    pub(in crate::output) fn can_forward(&self, queued_bytes: usize, batch_size: usize) -> bool {
        (self.pending_bytes == 0 && queued_bytes == 0)
            || self
                .storage_bytes()
                .saturating_add(queued_bytes)
                .saturating_add(batch_size)
                <= MAX_BUFFERED_BYTES
    }
}

#[cfg(test)]
#[path = "tests/capacity.rs"]
mod tests;
