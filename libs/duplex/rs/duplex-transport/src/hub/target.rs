use std::time::Duration;

use super::ProcessResult;

pub(crate) trait ScheduleTarget {
    fn process_next(&self, limit: usize, budget: Duration) -> ProcessResult;
    fn defer(&self, task: Box<dyn FnOnce()>);
}
