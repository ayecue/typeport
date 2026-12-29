use std::time::Duration;

pub(crate) struct ProcessResult {
    pub(crate) count: usize,
    pub(crate) has_next: bool,
    pub(crate) elapsed: Duration,
}
