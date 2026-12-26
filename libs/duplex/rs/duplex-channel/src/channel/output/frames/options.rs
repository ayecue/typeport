use duplex_core::ConnectionId;
use duplex_transport::Bundle;

pub(in crate::channel) struct FrameOptions {
    pub(in crate::channel) connection: ConnectionId,
    pub(in crate::channel) bundle: Bundle,
    pub(in crate::channel) minor: u16,
}
