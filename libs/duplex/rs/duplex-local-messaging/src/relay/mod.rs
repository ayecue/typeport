//! Split a relay's callbacks from its polling task. Only the new pair's relay
//! end can defer acknowledgments across polls or send a close batch.
mod input;
mod output;
mod port;

pub use input::{InputControl, RelayReceiver};
pub use output::{OutputStatus, RelaySender};
pub use port::RelayPort;
