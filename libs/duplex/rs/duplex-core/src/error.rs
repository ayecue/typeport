use std::convert::Infallible;
use std::fmt::Debug;

use typedef_core::{Requirement, ValidationError};

use crate::definition::{self, ErrorCode, Violation};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeFailure {
    #[error("{0}")]
    Value(String),
    #[error("{0}")]
    Migration(ErrorCode),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeFailure {
    #[error("{0}")]
    Value(String),
    #[error("a message frame read as a control")]
    MessageAsControl,
    #[error("an acknowledgement of no connection")]
    EmptyConnection,
    #[error("a batch of no slices")]
    EmptyBatch,
    #[error("no error code {0}")]
    UnknownErrorCode(u32),
    #[error("the response didn't end")]
    ResponseEnd,
    #[error("the response ended without its start")]
    ResponseStart,
    #[error("an item of the response came before its start")]
    ResponseItemOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error<F: Debug = Infallible> {
    #[error("a message couldn't be encoded: {0}")]
    Encode(EncodeFailure),
    #[error("a message couldn't be decoded: {0}")]
    Decode(DecodeFailure),
    #[error("the message failed: {0:?}")]
    Failure(F),
    #[error("{0}")]
    Rejection(ErrorCode),
    #[error("{0}")]
    ChannelEnd(ErrorCode),
    #[error("a value doesn't meet its requirement: {0:?}")]
    Invalid(Violation),
    #[error("the message isn't part of the protocol version this connection uses")]
    Unavailable,
}

impl Error {
    pub(crate) fn from_migration_code(code: ErrorCode) -> Self {
        match code {
            ErrorCode::UnsupportedVersion => Self::Unavailable,
            code => Self::Encode(EncodeFailure::Migration(code)),
        }
    }

    #[must_use]
    pub fn cast_failure<F: Debug>(self) -> Error<F> {
        match self {
            Self::Encode(failure) => Error::Encode(failure),
            Self::Decode(failure) => Error::Decode(failure),
            Self::Failure(never) => match never {},
            Self::Rejection(code) => Error::Rejection(code),
            Self::ChannelEnd(code) => Error::ChannelEnd(code),
            Self::Invalid(violation) => Error::Invalid(violation),
            Self::Unavailable => Error::Unavailable,
        }
    }
}

impl From<typecast_binary::Error> for Error {
    fn from(error: typecast_binary::Error) -> Self {
        Self::from_codec_error(error)
    }
}

impl From<ValidationError> for Error {
    fn from(error: ValidationError) -> Self {
        Self::Invalid(Violation {
            path: error.path,
            requirement: error.requirement.into(),
        })
    }
}

impl From<Requirement> for definition::Requirement {
    fn from(requirement: Requirement) -> Self {
        match requirement {
            Requirement::MinLength => Self::MinLength,
            Requirement::MaxLength => Self::MaxLength,
            Requirement::Minimum => Self::Minimum,
            Requirement::Maximum => Self::Maximum,
            Requirement::Pattern => Self::Pattern,
        }
    }
}
