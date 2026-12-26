use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use duplex_scheduler::{
    Clock, DeferredTask, LocalTask, ManualClock, ManualTimer, Scheduler, Sleep,
};

type Callbacks = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

#[derive(Clone, Default)]
pub struct CallbackScheduler {
    callbacks: Callbacks,
    pub clock: ManualClock,
}

impl CallbackScheduler {
    pub fn run(&self) -> usize {
        let mut count = 0;

        loop {
            let callback = self.callbacks.borrow_mut().pop_front();
            let Some(callback) = callback else {
                return count;
            };

            callback();
            count += 1;
        }
    }
}

impl Clock for CallbackScheduler {
    fn now(&self) -> Duration {
        self.clock.now()
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        Sleep::from_scheduler(self, delay)
    }
}

impl Scheduler for CallbackScheduler {
    type Timer = ManualTimer;

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.callbacks.borrow_mut().push_back(task);
    }

    fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> ManualTimer {
        self.clock.schedule_timeout(delay, task)
    }

    fn schedule_interval(&self, _interval: Duration, _task: Box<dyn Fn()>) -> ManualTimer {
        ManualClock::create_idle_timer()
    }

    fn spawn(&self, task: LocalTask) {
        DeferredTask::spawn(self, task);
    }
}
