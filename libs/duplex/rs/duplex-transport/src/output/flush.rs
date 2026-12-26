use std::cell::Cell;

use duplex_strategy::OrderedPlanner;

use crate::DefaultPlanner;

pub(in crate::output) struct FlushSchedule {
    threshold: Cell<usize>,
    has_pending: Cell<bool>,
    prompt: Cell<bool>,
}

impl Default for FlushSchedule {
    fn default() -> Self {
        Self {
            threshold: Cell::new(DefaultPlanner::flush_threshold(0)),
            has_pending: Cell::new(false),
            prompt: Cell::new(false),
        }
    }
}

impl FlushSchedule {
    pub(in crate::output) fn should_flush_now(&self, pending_bytes: usize) -> bool {
        pending_bytes >= self.threshold.get()
    }

    pub(in crate::output) fn update_threshold(&self, pending_bytes: usize) {
        self.threshold
            .set(DefaultPlanner::flush_threshold(pending_bytes));
    }

    pub(in crate::output) fn clear_flush_request(&self) {
        self.has_pending.set(false);
    }

    pub(in crate::output) fn begin_prompt(&self) -> bool {
        self.has_pending.get() && !self.prompt.replace(true)
    }

    pub(in crate::output) fn finish_deferred_flush(&self) -> bool {
        self.prompt.set(false);

        self.has_pending.get()
    }

    pub(in crate::output) fn request_deferred_flush(&self) -> bool {
        !self.has_pending.replace(true)
    }
}
