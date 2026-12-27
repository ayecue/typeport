pub mod future;
#[cfg(feature = "tokio")]
pub mod local;
mod scheduler;
mod tasks;
pub use scheduler::ManualScheduler;
pub use tasks::TaskQueue;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
