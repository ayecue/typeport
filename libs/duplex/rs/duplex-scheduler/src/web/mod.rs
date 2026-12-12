mod timer;

use std::time::Duration;

pub use self::timer::WebTimer;
use crate::{Clock, LocalTask, Scheduler, Sleep};

#[derive(Debug, Clone, Copy, Default)]
pub struct WebScheduler;

impl Clock for WebScheduler {
    fn now(&self) -> Duration {
        WebTimer::now()
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        Sleep::from_scheduler(self, delay)
    }
}

impl Scheduler for WebScheduler {
    type Timer = WebTimer;

    fn defer(&self, task: Box<dyn FnOnce()>) {
        wasm_bindgen_futures::spawn_local(async move { task() });
    }

    fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> WebTimer {
        WebTimer::start_timeout(delay, task)
    }

    fn schedule_interval(&self, interval: Duration, task: Box<dyn Fn()>) -> WebTimer {
        WebTimer::start_interval(interval, task)
    }

    fn spawn(&self, task: LocalTask) {
        wasm_bindgen_futures::spawn_local(task);
    }
}
