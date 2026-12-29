use duplex_core::ErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PortError {
    #[error("local receiver closed: {0}")]
    Closed(ErrorCode),
    #[error("local receiver rejected the batch: {0}")]
    Rejection(ErrorCode),
}
