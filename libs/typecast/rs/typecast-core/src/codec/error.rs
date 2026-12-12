use typedef_core::ValidationError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecFailure {
    Encode(String),
    /// The value's variant or member is newer than the writer's minor.
    Unavailable,
    Decode(String),
    Invalid(ValidationError),
}

pub trait CodecError: std::error::Error + From<ValidationError> + 'static {
    fn into_failure(self) -> CodecFailure;
}
