#[cfg(feature = "drivers")]
pub mod drivers;
mod files;
pub mod fixtures;
mod runtime;
mod transport;

pub use duplex_scheduler::{ManualClock, ManualTimer};
pub use files::{binary, generation};
#[cfg(feature = "tokio")]
pub use runtime::local;
pub use runtime::{ManualScheduler, TaskQueue, future};
pub use transport::{Memory, MemoryQueue, Recorder, frames};

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
