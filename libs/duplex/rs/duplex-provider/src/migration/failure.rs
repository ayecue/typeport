use duplex_core::ErrorCode;
use duplex_transport::{EncodeFailure, Error};
use typecast_core::{CodecError, CodecFailure};
use typedef_core::MigrationError;

#[doc(hidden)]
pub struct MigrationFailure;

impl MigrationFailure {
    pub fn convert<T>(convert: impl FnOnce() -> Result<T, MigrationError>) -> Result<T, ErrorCode> {
        convert().map_err(|_| ErrorCode::UnsupportedVersion)
    }

    #[must_use]
    pub fn from_codec(error: impl CodecError) -> ErrorCode {
        match error.into_failure() {
            CodecFailure::Unavailable => ErrorCode::UnsupportedVersion,
            _ => ErrorCode::MalformedMessage,
        }
    }

    pub(super) fn map_code(code: ErrorCode) -> Error {
        match code {
            ErrorCode::UnsupportedVersion => Error::Unavailable,
            code => Error::Encode(EncodeFailure::Code(code)),
        }
    }
}

#[cfg(test)]
#[path = "tests/failure.rs"]
mod tests;
