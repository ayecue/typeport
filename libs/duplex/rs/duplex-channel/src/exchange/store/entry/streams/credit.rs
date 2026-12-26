use duplex_core::ConnectionId;
use duplex_core::definition::FrameKind;

use crate::keys::EntryId;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct CreditTarget {
    pub(crate) id: EntryId,
    pub(crate) kind: FrameKind,
    pub(crate) connection: ConnectionId,
    pub(crate) exchange_id: u32,
    pub(crate) input_complete: bool,
}
