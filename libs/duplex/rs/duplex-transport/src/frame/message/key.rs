const KEY_SHIFT: u32 = 1;
const HAS_ID: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MessageKey {
    pub(crate) type_id: u32,
    pub(crate) has_id: bool,
}

impl MessageKey {
    pub(crate) fn from_u32(key: u32) -> Self {
        Self {
            type_id: key >> KEY_SHIFT,
            has_id: key & HAS_ID == HAS_ID,
        }
    }

    pub(crate) fn to_u32(self) -> u32 {
        (self.type_id << KEY_SHIFT) | (u32::from(self.has_id) * HAS_ID)
    }
}
