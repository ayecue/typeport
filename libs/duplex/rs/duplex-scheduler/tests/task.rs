use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};

use crate::support::task::CallbackScheduler;

#[test]
fn should_poll_a_deferred_task_first_in_a_callback() {
    let scheduler = CallbackScheduler::default();
    let has_ended = Rc::new(Cell::new(false));
    let end_flag = Rc::clone(&has_ended);

    scheduler.spawn(Box::pin(async move { end_flag.set(true) }));

    assert!(!has_ended.get());
    assert_eq!(scheduler.run(), 1);
    assert!(has_ended.get());
}

#[test]
fn should_poll_a_deferred_task_again_once_woken() {
    let scheduler = CallbackScheduler::default();
    let steps = Rc::new(Cell::new(0));
    let (sleeper, step) = (scheduler.clone(), Rc::clone(&steps));

    scheduler.spawn(Box::pin(async move {
        step.set(1);
        sleeper.sleep(Duration::from_secs(1)).await;
        step.set(2);
    }));
    scheduler.run();

    assert_eq!(steps.get(), 1);
    assert_eq!(scheduler.run(), 0);

    scheduler.clock.advance(Duration::from_secs(1));

    assert_eq!(scheduler.run(), 1);
    assert_eq!(steps.get(), 2);
}

#[test]
fn should_defer_one_poll_for_wakes_before_it_runs() {
    let scheduler = CallbackScheduler::default();
    let polls = Rc::new(Cell::new(0));
    let count = Rc::clone(&polls);

    scheduler.spawn(Box::pin(std::future::poll_fn(move |context| {
        count.set(count.get() + 1);

        if count.get() < 3 {
            context.waker().wake_by_ref();
            context.waker().wake_by_ref();

            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })));

    assert_eq!(scheduler.run(), 3);
    assert_eq!(polls.get(), 3);
}
