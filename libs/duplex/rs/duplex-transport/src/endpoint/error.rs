use duplex_core::ErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationError {
    #[error("the transport disconnected: {0}")]
    TransportEnd(ErrorCode),
    #[error("the driver does not support this role")]
    UnsupportedRole,
    #[error("this role already has an endpoint for the channel")]
    Duplicate,
}
