#[cfg(feature = "child")]
mod child;
mod connection;
#[cfg(feature = "host")]
mod host;

#[cfg(feature = "child")]
pub use child::{PanicPolicy, Worker};
pub use connection::TRANSPORT;
#[cfg(feature = "host")]
pub use host::{
    Child, Command, Exit, ExitFuture, PreparedProcess, Process, ProcessError, ProcessThread,
    StderrLineCallback, StderrMode,
};
