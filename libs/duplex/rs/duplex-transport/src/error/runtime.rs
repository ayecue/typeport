use std::convert::Infallible;
use std::fmt::Debug;

use super::{DecodeFailure, EncodeFailure};
use crate::definition::{ErrorCode, Violation};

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
        match error {
            typecast_binary::Error::Encode(typecast_binary::EncodeFailure::Unavailable) => {
                Self::Unavailable
            }
            typecast_binary::Error::Encode(failure) => {
                Self::Encode(EncodeFailure::Value(failure.to_string()))
            }
            typecast_binary::Error::Decode(failure) => {
                Self::Decode(DecodeFailure::Value(failure.to_string()))
            }
            typecast_binary::Error::Invalid(error) => Self::Invalid(error.into()),
        }
    }
}
