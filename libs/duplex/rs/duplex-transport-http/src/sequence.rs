use std::cell::Cell;

#[derive(Default)]
pub struct Cursor(Cell<u64>);

impl Cursor {
    pub fn sequence(&self) -> u64 {
        self.0.get()
    }

    /// Both successful POSTs and polls may contain the same records.
    pub fn advance(&self, sequence: u64) -> bool {
        if self.sequence().checked_add(1) != Some(sequence) {
            return false;
        }

        self.0.set(sequence);

        true
    }
}
