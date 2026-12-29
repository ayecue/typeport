use duplex_core::{ConnectionId, MessageRequirementTable};

pub(super) struct OutputTarget {
    pub(super) exchange_id: u32,
    pub(super) type_id: u32,
    pub(super) connection: ConnectionId,
    pub(super) requirements: &'static MessageRequirementTable,
    pub(super) item_count: u32,
}
