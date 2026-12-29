use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use crate::{Clock, LocalTask, Scheduler, Sleep};

pub struct TimerGuard(pub Rc<Cell<bool>>);

impl Drop for TimerGuard {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

pub struct CountingWaker {
    pub count: Arc<AtomicUsize>,
}

impl Wake for CountingWaker {
    fn wake(self: Arc<Self>) {
        self.count.fetch_add(1, Ordering::SeqCst);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.count.fetch_add(1, Ordering::SeqCst);
    }
}

type TaskQueue = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

#[derive(Clone, Default)]
pub struct SchedulerProbe {
    queue: TaskQueue,
}

impl SchedulerProbe {
    pub fn pending_tasks(&self) -> usize {
        self.queue.borrow().len()
    }

    pub fn run_one(&self) -> bool {
        let task = self.queue.borrow_mut().pop_front();

        if let Some(task) = task {
            task();

            return true;
        }

        false
    }
}

impl Clock for SchedulerProbe {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn sleep(&self, _delay: Duration) -> Sleep {
        Sleep::ready()
    }
}

impl Scheduler for SchedulerProbe {
    type Timer = ();

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.queue.borrow_mut().push_back(task);
    }

    fn schedule_timeout(&self, _delay: Duration, task: Box<dyn FnOnce()>) -> Self::Timer {
        self.defer(task);
    }

    fn schedule_interval(&self, _interval: Duration, _task: Box<dyn Fn()>) -> Self::Timer {}

    fn spawn(&self, task: LocalTask) {
        self.defer(Box::new(move || {
            let mut task = task;
            let _ = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        }));
    }
}

pub struct WakeTwiceFuture {
    pub polls: Rc<Cell<u32>>,
}

impl Future for WakeTwiceFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let count = self.polls.get() + 1;

        self.polls.set(count);
        if count >= 2 {
            return Poll::Ready(());
        }

        context.waker().wake_by_ref();
        context.waker().wake_by_ref();

        Poll::Pending
    }
}
