use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;

#[derive(Clone, Copy)]
pub(in crate::channel) struct PendingClose {
    pub(super) token: u64,
    pub(in crate::channel) connection: ConnectionId,
    pub(in crate::channel) generation: u64,
    pub(in crate::channel) reason: ErrorCode,
}
