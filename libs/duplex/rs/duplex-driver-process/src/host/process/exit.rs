use std::fmt;
use std::process::ExitStatus;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    /// `None` represents an in-process worker without an exit status.
    pub status: Option<ExitStatus>,
    /// Set when `Process::stop` or `kill` terminates the worker.
    pub is_kill: bool,
    pub run_time: Duration,
}

impl fmt::Display for Exit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            Some(status) if self.is_kill => write!(formatter, "the host killed it ({status})"),
            Some(status) => write!(formatter, "{status}"),
            None => formatter.write_str("its thread ended"),
        }
    }
}
