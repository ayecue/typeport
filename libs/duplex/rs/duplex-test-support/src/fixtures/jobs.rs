#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "jobs/jobs_client.generated.rs"]
pub mod jobs_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "jobs/jobs_provider.generated.rs"]
pub mod jobs_provider;

#[cfg(all(feature = "tokio", not(target_family = "wasm")))]
impl TryFrom<duplex_channel::HandlerError> for jobs_provider::JobFailure {
    type Error = duplex_channel::HandlerError;

    fn try_from(error: duplex_channel::HandlerError) -> Result<Self, Self::Error> {
        Ok(match error {
            duplex_channel::HandlerError::Panic(_) => Self::Panic,
            duplex_channel::HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}

#[cfg(all(feature = "tokio", not(target_family = "wasm")))]
impl TryFrom<duplex_channel::HandlerError> for jobs_client::JobFailure {
    type Error = duplex_channel::HandlerError;

    fn try_from(error: duplex_channel::HandlerError) -> Result<Self, Self::Error> {
        Ok(match error {
            duplex_channel::HandlerError::Panic(_) => Self::Panic,
            duplex_channel::HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}
