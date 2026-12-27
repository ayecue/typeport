mod error;
mod port;
mod receiver;
pub mod relay;
mod sender;
mod slot;

pub use error::PortError;
pub use port::Port;
pub use receiver::{PortReceiver, ReceivedBatch};
pub use sender::PortSender;

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
