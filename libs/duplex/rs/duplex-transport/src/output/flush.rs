use std::cell::Cell;

pub(in crate::output) struct FlushSchedule {
    threshold: Cell<usize>,
    has_pending: Cell<bool>,
    prompt: Cell<bool>,
}

impl FlushSchedule {
    pub(in crate::output) fn new(initial_threshold: usize) -> Self {
        Self {
            threshold: Cell::new(initial_threshold.max(1)),
            has_pending: Cell::new(false),
            prompt: Cell::new(false),
        }
    }

    pub(in crate::output) fn should_flush_now(&self, pending_bytes: usize) -> bool {
        pending_bytes >= self.threshold.get()
    }

    pub(in crate::output) fn update_threshold(&self, next_threshold: usize) {
        self.threshold.set(next_threshold.max(1));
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
