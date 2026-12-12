use typecast_binary::{DecodeFailure, EncodeFailure};
use typecast_core::{CodecError, CodecFailure};
use typedef_core::ValidationError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a value couldn't be encoded: {0}")]
    Encode(EncodeFailure),
    #[error("a value couldn't be decoded: {0}")]
    Decode(DecodeFailure),
    #[error("a value doesn't meet its requirement: {0:?}")]
    Invalid(ValidationError),
    #[error("{0}")]
    Field(FieldFailure),
    #[error("a value couldn't be encoded: a number isn't finite")]
    NonFinite,
    #[error(
        "a value couldn't be encoded: `{item}` needs minor {since}, but the writer writes minor {minor}"
    )]
    Unavailable {
        item: &'static str,
        since: u16,
        minor: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct FieldFailure {
    pub variant: Option<u32>,
    pub message: String,
}

impl Error {
    #[must_use]
    pub fn with_variant(self, index: u32) -> Self {
        match self {
            Self::Field(failure) => Self::Field(FieldFailure {
                variant: Some(index),
                ..failure
            }),
            error => error,
        }
    }
}

impl From<ValidationError> for Error {
    fn from(error: ValidationError) -> Self {
        Self::Invalid(error)
    }
}

impl CodecError for Error {
    fn into_failure(self) -> CodecFailure {
        match self {
            Self::Encode(EncodeFailure::Unavailable) | Self::Unavailable { .. } => {
                CodecFailure::Unavailable
            }
            Self::Encode(failure) => CodecFailure::Encode(failure.to_string()),
            Self::Decode(failure) => CodecFailure::Decode(failure.to_string()),
            Self::Field(failure) => CodecFailure::Decode(failure.to_string()),
            Self::Invalid(error) => CodecFailure::Invalid(error),
            Self::NonFinite => CodecFailure::Encode(self.to_string()),
        }
    }
}
