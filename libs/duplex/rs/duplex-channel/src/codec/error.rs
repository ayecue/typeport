use duplex_transport::{DecodeFailure, EncodeFailure, Error};
use typecast_core::{CodecError, CodecFailure};
use typedef_core::ValidationError;

/// Maps application codec and validation errors. All of the types belong to other crates,
/// so the orphan rule prevents `From` implementations here.
pub(crate) struct ErrorMapper;

impl ErrorMapper {
    pub(crate) fn map_codec(error: impl CodecError) -> Error {
        match error.into_failure() {
            CodecFailure::Encode(message) => Error::Encode(EncodeFailure::Value(message)),
            CodecFailure::Unavailable => Error::Unavailable,
            CodecFailure::Decode(message) => Error::Decode(DecodeFailure::Value(message)),
            CodecFailure::Invalid(error) => Self::map_validation(error),
        }
    }

    pub(crate) fn map_validation(error: ValidationError) -> Error {
        Error::Invalid(error.into())
    }
}

#[cfg(test)]
#[path = "tests/error.rs"]
mod tests;
