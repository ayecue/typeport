use slotmap::{Key, KeyData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteWaiterKey(KeyData);

impl WriteWaiterKey {
    pub fn new(key: impl Key) -> Self {
        Self(key.data())
    }
}
