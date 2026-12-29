use duplex_core::{ErrorCode, Role};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AttachError {
    #[error("channel {channel} already has a {role:?} endpoint")]
    Duplicate { channel: u32, role: Role },
    #[error("the transport disconnected: {0}")]
    TransportEnd(ErrorCode),
}
