/// Only the scheduling endpoint interprets the tag and the generation key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkToken {
    key: u64,
    tag: u8,
    needs_capacity: bool,
}

impl WorkToken {
    pub fn new(tag: u8, key: u64, needs_capacity: bool) -> Self {
        Self {
            key,
            tag,
            needs_capacity,
        }
    }

    pub fn parts(self) -> (u8, u64) {
        (self.tag, self.key)
    }

    pub(crate) fn needs_capacity(self) -> bool {
        self.needs_capacity
    }
}
