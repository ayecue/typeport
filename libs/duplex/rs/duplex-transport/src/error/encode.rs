use crate::definition::ErrorCode;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeFailure {
    #[error("{0}")]
    Value(String),
    #[error("{0}")]
    Code(ErrorCode),
}
