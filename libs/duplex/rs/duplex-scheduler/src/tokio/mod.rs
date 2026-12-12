mod tasks;
mod timer;

use std::rc::Rc;
use std::time::Duration;

use ::tokio::time::Instant;

use self::tasks::TaskQueue;
pub use self::timer::TokioTimer;
use crate::{Clock, LocalTask, Scheduler, Sleep};

#[derive(Clone)]
pub struct TokioScheduler(Rc<State>);

struct State {
    tasks: TaskQueue,
    start: Instant,
}

impl TokioScheduler {
    #[must_use]
    pub fn new() -> Self {
        Self(Rc::new(State {
            tasks: TaskQueue::default(),
            start: Instant::now(),
        }))
    }
}

impl Default for TokioScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for TokioScheduler {
    fn now(&self) -> Duration {
        self.0.start.elapsed()
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        Sleep::new(::tokio::time::sleep(delay))
    }
}

impl Scheduler for TokioScheduler {
    type Timer = TokioTimer;

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.0.tasks.defer(task);
    }

    fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> TokioTimer {
        TokioTimer::start_timeout(delay, task)
    }

    fn schedule_interval(&self, interval: Duration, task: Box<dyn Fn()>) -> TokioTimer {
        TokioTimer::start_interval(interval, task)
    }

    fn spawn(&self, task: LocalTask) {
        ::tokio::task::spawn_local(task);
    }
}
