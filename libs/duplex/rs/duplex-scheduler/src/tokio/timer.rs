use std::time::Duration;

use ::tokio::task::{self, JoinHandle};
use ::tokio::time::{self, MissedTickBehavior};

pub struct TokioTimer(JoinHandle<()>);

impl TokioTimer {
    pub(super) fn start_interval(interval: Duration, task: Box<dyn Fn()>) -> Self {
        let first = time::Instant::now() + interval;

        Self(task::spawn_local(async move {
            let mut ticks = time::interval_at(first, interval);

            ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

            loop {
                ticks.tick().await;
                task();
            }
        }))
    }

    pub(super) fn start_timeout(delay: Duration, task: Box<dyn FnOnce()>) -> Self {
        let sleep = time::sleep(delay);

        Self(task::spawn_local(async move {
            sleep.await;
            task();
        }))
    }
}

impl Drop for TokioTimer {
    fn drop(&mut self) {
        self.0.abort();
    }
}
