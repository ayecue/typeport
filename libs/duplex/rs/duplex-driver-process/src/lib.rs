#[cfg(feature = "host")]
mod host;
#[cfg(feature = "worker")]
mod worker;

#[cfg(feature = "host")]
pub use host::{
    Child, Command, Exit, ExitFuture, PlainProcess, Process, ProcessError, ProcessThread,
    StderrLineCallback, StderrMode,
};
#[cfg(feature = "worker")]
pub use worker::{HandlerError, HandlerThread, PanicPolicy, ResponseWriter, Worker};

/// Protocols select this transport with `flavour stdio`.
pub const TRANSPORT: &str = "stdio";
