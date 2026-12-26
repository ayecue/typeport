#[rustfmt::skip]
#[path = "jobs_client.generated.rs"]
pub mod jobs_client;
#[rustfmt::skip]
#[path = "jobs_provider.generated.rs"]
pub mod jobs_provider;
pub mod gate;
pub mod pair;

use duplex_channel::HandlerError;

impl TryFrom<HandlerError> for jobs_provider::JobFailure {
    type Error = HandlerError;

    fn try_from(error: HandlerError) -> Result<Self, HandlerError> {
        Ok(match error {
            HandlerError::Panic(_) => Self::Panic,
            HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}

impl TryFrom<HandlerError> for jobs_client::JobFailure {
    type Error = HandlerError;

    fn try_from(error: HandlerError) -> Result<Self, HandlerError> {
        Ok(match error {
            HandlerError::Panic(_) => Self::Panic,
            HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}
