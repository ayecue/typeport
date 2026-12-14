use thiserror::Error;
use tokio::runtime::Handle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the thread of the call ended")]
pub struct ThreadEnd;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CallError {
    #[error("the thread of the call ended")]
    ThreadEnd,
    /// Blocking on a Tokio runtime thread can deadlock the runtime.
    #[error("a blocking call can't wait on a thread that runs a Tokio runtime")]
    WouldBlock,
}

impl CallError {
    pub(super) fn check_thread() -> Result<(), Self> {
        if Handle::try_current().is_ok() {
            return Err(Self::WouldBlock);
        }

        Ok(())
    }
}

impl From<ThreadEnd> for CallError {
    fn from(_: ThreadEnd) -> Self {
        Self::ThreadEnd
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the caller dropped the stream")]
pub struct Cancellation;
