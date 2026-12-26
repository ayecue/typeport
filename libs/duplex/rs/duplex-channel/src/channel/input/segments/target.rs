use duplex_core::MessageRequirementTable;

use crate::keys::EntryId;

pub(super) struct FrameTarget {
    pub(super) id: EntryId,
    pub(super) type_id: u32,
    pub(super) requirements: &'static MessageRequirementTable,
    pub(super) item_count: u32,
}
