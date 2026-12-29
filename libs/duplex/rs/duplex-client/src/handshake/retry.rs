use std::cell::Cell;

#[derive(Default)]
pub(super) struct RetryCounter(Cell<usize>);

impl RetryCounter {
    /// Counts one check and returns whether another `Open` may be sent.
    pub(super) fn advance(&self, threshold: usize) -> bool {
        self.0.update(|checks| checks + 1);

        self.0.get() <= threshold
    }
}
