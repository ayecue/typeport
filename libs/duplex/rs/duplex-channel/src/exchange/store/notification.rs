use duplex_core::ConnectionId;

use crate::codec::Body;

pub(crate) struct Notification {
    pub(crate) type_id: u32,
    pub(crate) connection: ConnectionId,
    pub(crate) limit: u32,
    pub(crate) body: Body,
}
