#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "work/work_client.generated.rs"]
pub mod work_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "work/work_provider.generated.rs"]
pub mod work_provider;

#[cfg(all(feature = "tokio", not(target_family = "wasm")))]
impl TryFrom<duplex_channel::HandlerError> for work_provider::WorkFailure {
    type Error = duplex_channel::HandlerError;

    fn try_from(error: duplex_channel::HandlerError) -> Result<Self, Self::Error> {
        Ok(match error {
            duplex_channel::HandlerError::Panic(_) => Self::Panic,
            duplex_channel::HandlerError::ThreadEnd => Self::ThreadEnd,
        })
    }
}
