use crate::definition::{ErrorCode, Violation};
use crate::error::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    Code(ErrorCode),
    Invalid(Box<Violation>),
}

impl Rejection {
    pub fn from_error(error: &Error) -> Self {
        match error {
            Error::Unavailable => Self::Code(ErrorCode::UnsupportedVersion),
            Error::Rejection(code) => Self::Code(*code),
            Error::Invalid(violation) => Self::Invalid(Box::new(violation.clone())),
            _ => Self::Code(ErrorCode::MalformedMessage),
        }
    }

    pub fn code(&self) -> ErrorCode {
        match self {
            // Only the Invalid variant carries the violation required by the frame decoder.
            Self::Code(ErrorCode::Invalid) => ErrorCode::HandlerFailure,
            Self::Code(code) => *code,
            Self::Invalid(_) => ErrorCode::Invalid,
        }
    }

    pub fn error(&self) -> Error {
        match self {
            Self::Code(code) => Error::Rejection(*code),
            Self::Invalid(violation) => Error::Invalid((**violation).clone()),
        }
    }
}

impl From<ErrorCode> for Rejection {
    fn from(code: ErrorCode) -> Self {
        Self::Code(code)
    }
}
