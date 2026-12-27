mod clock;
#[cfg(feature = "manual")]
mod manual;
mod sleep;
mod task;
#[cfg(feature = "tokio")]
mod tokio;
#[cfg(feature = "web")]
mod web;

pub use clock::{Clock, Scheduler};
#[cfg(feature = "manual")]
pub use manual::{ManualClock, ManualTimer};
pub use sleep::Sleep;
pub use task::{DeferredTask, LocalTask};
#[cfg(feature = "tokio")]
pub use tokio::{TokioScheduler, TokioTimer};
#[cfg(feature = "web")]
pub use web::{WebScheduler, WebTimer};

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
