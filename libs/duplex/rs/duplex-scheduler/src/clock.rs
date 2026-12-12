use std::rc::Rc;
use std::time::Duration;

use crate::{LocalTask, Sleep};

pub trait Clock {
    fn now(&self) -> Duration;
    fn sleep(&self, delay: Duration) -> Sleep;
}

impl<C: Clock + ?Sized> Clock for Rc<C> {
    fn now(&self) -> Duration {
        C::now(self)
    }

    fn sleep(&self, delay: Duration) -> Sleep {
        C::sleep(self, delay)
    }
}

pub trait Scheduler: Clock + Clone + 'static {
    type Timer: 'static;

    fn defer(&self, task: Box<dyn FnOnce()>);
    fn schedule_timeout(&self, delay: Duration, task: Box<dyn FnOnce()>) -> Self::Timer;
    fn schedule_interval(&self, interval: Duration, task: Box<dyn Fn()>) -> Self::Timer;
    fn spawn(&self, task: LocalTask);
}
