use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};

use crate::future::Executor;
use crate::test_support::{FlagFuture, WakeOnceFuture};
use crate::{ManualScheduler, MemoryQueue, Recorder, TaskQueue};

#[test]
fn should_queue_scheduler_tasks_and_record_intervals_on_manual_clock() {
    let scheduler = ManualScheduler::default();
    let order = Rc::new(RefCell::new(Vec::new()));

    assert_eq!(scheduler.now(), Duration::ZERO);
    scheduler.advance(Duration::from_millis(25));
    assert_eq!(scheduler.now(), Duration::from_millis(25));

    let first_order = Rc::clone(&order);

    scheduler.defer(Box::new(move || first_order.borrow_mut().push(1)));

    let second_order = Rc::clone(&order);
    let nested_order = Rc::clone(&order);

    scheduler.defer(Box::new(move || {
        second_order.borrow_mut().push(2);
        nested_order.borrow_mut().push(3);
    }));

    assert!(scheduler.run_task());
    assert_eq!(*order.borrow(), vec![1]);
    assert!(scheduler.run_task());
    assert_eq!(*order.borrow(), vec![1, 2, 3]);
    assert!(!scheduler.run_task());

    let during_tasks = Rc::new(RefCell::new(Vec::new()));
    let outer_log = Rc::clone(&during_tasks);
    let inner_log = Rc::clone(&during_tasks);
    let nested_scheduler = scheduler.clone();

    scheduler.defer(Box::new(move || {
        nested_scheduler.defer(Box::new(move || inner_log.borrow_mut().push("nested")));
        outer_log.borrow_mut().push("outer");
    }));
    scheduler.run_tasks_once();
    assert_eq!(*during_tasks.borrow(), vec!["outer"]);
    assert!(scheduler.run_task());
    assert_eq!(*during_tasks.borrow(), vec!["outer", "nested"]);
    assert!(!scheduler.run_task());

    let timer_one = scheduler.schedule_interval(Duration::from_secs(3), Box::new(|| {}));
    let timer_two = scheduler.schedule_interval(Duration::from_secs(5), Box::new(|| {}));

    assert_eq!(
        scheduler.intervals(),
        vec![Duration::from_secs(3), Duration::from_secs(5)]
    );
    drop((timer_one, timer_two));
    assert_eq!(scheduler.intervals().len(), 2);
}

#[test]
fn should_poll_task_queue_only_reporting_progress_when_tasks_complete() {
    let queue = TaskQueue::default();

    assert!(!queue.poll());

    let flag = Rc::new(Cell::new(false));
    let completed = Rc::new(Cell::new(0));

    queue.spawn(FlagFuture::create(Rc::clone(&flag), Rc::clone(&completed)));

    assert!(!queue.poll());
    assert_eq!(completed.get(), 0);
    flag.set(true);
    assert!(queue.poll());
    assert_eq!(completed.get(), 1);
    assert!(!queue.poll());
    assert_eq!(completed.get(), 1);

    let second_completed = Rc::new(Cell::new(0));

    queue.spawn(FlagFuture::create(
        Rc::new(Cell::new(true)),
        Rc::clone(&second_completed),
    ));
    queue.run(&MemoryQueue::default());
    assert_eq!(second_completed.get(), 1);
    assert!(!queue.poll());
}

#[test]
fn should_run_futures_to_completion_and_poll_or_panic_on_pending_ones() {
    assert_eq!(Executor::block_on(async { 7_u32 }), 7);
    assert_eq!(Executor::block_on(WakeOnceFuture::create()), 42);

    let mut pending = WakeOnceFuture::create();

    assert_eq!(Executor::poll(&mut pending), Poll::Pending);
    assert_eq!(Executor::poll_ready_output(async { "ready" }), "ready");

    let panicked = panic::catch_unwind(AssertUnwindSafe(|| {
        Executor::poll_ready_output(std::future::pending::<()>());
    }));

    assert!(panicked.is_err());
}

#[test]
fn should_share_recorder_buffer_across_cloned_callbacks() {
    let (values, record) = Recorder::create::<u32>();
    let also_record = record.clone();

    record(1);
    also_record(2);
    record(3);

    assert_eq!(*values.borrow(), vec![1, 2, 3]);
}
