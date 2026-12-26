use std::any::Any;
use std::convert::Infallible;
use std::panic::{self, AssertUnwindSafe};

use thiserror::Error;

use super::Outcome;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HandlerError {
    /// Not reported when the panic hook exits the process.
    #[error("the handler panicked: {0}")]
    Panic(String),
    /// Also returned when `HandlerThread` is dropped before the call runs.
    #[error("the handler thread ended")]
    ThreadEnd,
}

impl HandlerError {
    /// The result a call settles with: the handler's own, or the protocol failure its error converts into. With `None`,
    /// the dropped responder rejects the call with `DroppedMessage`.
    pub(super) fn resolve<T, F>(outcome: Outcome<T, F>) -> Option<Result<T, F>>
    where
        F: TryFrom<Self, Error = Self>,
    {
        match outcome {
            Ok(result) => Some(result),
            Err(error) => F::try_from(error).ok().map(Err),
        }
    }

    pub(super) fn catch<T>(call: impl FnOnce() -> T) -> Result<T, Self> {
        panic::catch_unwind(AssertUnwindSafe(call)).map_err(|payload| Self::from_payload(&*payload))
    }

    fn from_payload(payload: &(dyn Any + Send)) -> Self {
        let message = payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic without a message".to_owned());

        Self::Panic(message)
    }
}

/// A protocol's failure type converts a `HandlerError` into the failure the call fails with; an `Err` rejects the call
/// with `DroppedMessage`, as `Infallible` does.
impl TryFrom<HandlerError> for Infallible {
    type Error = HandlerError;

    fn try_from(error: HandlerError) -> Result<Self, HandlerError> {
        Err(error)
    }
}
