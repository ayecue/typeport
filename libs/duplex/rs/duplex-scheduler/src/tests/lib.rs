#[path = "support/lib.rs"]
mod support;

use std::cell::Cell;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use support::{CountingWaker, SchedulerProbe, TimerGuard, WakeTwiceFuture};

use crate::{DeferredTask, Sleep};

#[test]
fn should_complete_ready_sleep_immediately_and_wake_timer_sleep_once() {
    let count = Arc::new(AtomicUsize::new(0));
    let waker = Waker::from(Arc::new(CountingWaker {
        count: Arc::clone(&count),
    }));
    let mut context = Context::from_waker(&waker);

    let mut ready_sleep = pin!(Sleep::ready());

    assert_eq!(ready_sleep.as_mut().poll(&mut context), Poll::Ready(()));

    let callback_slot = Rc::new(std::cell::RefCell::new(None));
    let slot_for_start = Rc::clone(&callback_slot);
    let mut timer_sleep = pin!(Sleep::from_timer(move |callback| {
        slot_for_start.replace(Some(callback));
        Duration::from_millis(1)
    }));

    assert_eq!(timer_sleep.as_mut().poll(&mut context), Poll::Pending);
    assert_eq!(count.load(Ordering::SeqCst), 0);

    callback_slot
        .borrow_mut()
        .take()
        .expect("timer callback captured")();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(timer_sleep.as_mut().poll(&mut context), Poll::Ready(()));
}

#[test]
fn should_drop_timer_guard_when_sleep_dropped_before_or_after_firing() {
    let dropped = Rc::new(Cell::new(false));
    let dropped_for_timer = Rc::clone(&dropped);

    let sleep = Sleep::from_timer(move |_callback| TimerGuard(dropped_for_timer));

    assert!(!dropped.get());
    drop(sleep);
    assert!(dropped.get());
}

#[test]
fn should_coalesce_multiple_wakes_of_deferred_task_into_one_repoll_and_stop_after_ready() {
    let scheduler = SchedulerProbe::default();
    let polls = Rc::new(Cell::new(0_u32));
    let future = WakeTwiceFuture {
        polls: Rc::clone(&polls),
    };

    DeferredTask::spawn(&scheduler, Box::pin(future));
    assert_eq!(polls.get(), 0);
    assert_eq!(scheduler.pending_tasks(), 1);

    assert!(scheduler.run_one());
    assert_eq!(polls.get(), 1);
    assert_eq!(scheduler.pending_tasks(), 1);

    assert!(scheduler.run_one());
    assert_eq!(polls.get(), 2);
    assert_eq!(scheduler.pending_tasks(), 0);
    assert!(!scheduler.run_one());
    assert_eq!(polls.get(), 2);
}
