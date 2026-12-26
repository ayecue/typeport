use std::cell::Cell;

/// Input for the next attempt must wait for all nested end callbacks to return.
pub(in crate::channel) struct RetirementGuard<'a> {
    teardown_depth: &'a Cell<u32>,
}

impl<'a> RetirementGuard<'a> {
    pub(super) fn enter(teardown_depth: &'a Cell<u32>) -> Self {
        teardown_depth.set(teardown_depth.get() + 1);

        Self { teardown_depth }
    }
}

impl Drop for RetirementGuard<'_> {
    fn drop(&mut self) {
        self.teardown_depth.set(self.teardown_depth.get() - 1);
    }
}
