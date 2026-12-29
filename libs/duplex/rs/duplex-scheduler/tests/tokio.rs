use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler, TokioScheduler};

use crate::support::tokio::LocalRuntime;

#[test]
fn should_run_deferred_tasks_in_order() {
    LocalRuntime::run(async {
        let scheduler = TokioScheduler::new();
        let order = Rc::new(RefCell::new(Vec::new()));

        for index in 0..3 {
            let order = Rc::clone(&order);

            scheduler.defer(Box::new(move || order.borrow_mut().push(index)));
        }

        tokio::task::yield_now().await;

        assert_eq!(*order.borrow(), [0, 1, 2]);
    });
}

#[test]
fn should_sleep_and_fire_timers_on_tokios_clock() {
    LocalRuntime::run(async {
        let scheduler = TokioScheduler::new();
        let fire_count = Rc::new(RefCell::new(0));
        let _timer = {
            let fire_count = Rc::clone(&fire_count);

            scheduler.schedule_interval(
                Duration::from_secs(1),
                Box::new(move || *fire_count.borrow_mut() += 1),
            )
        };

        scheduler.sleep(Duration::from_millis(3_500)).await;

        assert_eq!(*fire_count.borrow(), 3);
        assert!(scheduler.now() >= Duration::from_millis(3_500));
    });
}

#[test]
fn should_measure_timeouts_and_intervals_from_scheduling() {
    LocalRuntime::run(async {
        let scheduler = TokioScheduler::new();
        let times = Rc::new(RefCell::new(Vec::new()));
        let observe = || {
            let times = Rc::clone(&times);
            let clock = scheduler.clone();

            Box::new(move || times.borrow_mut().push(clock.now()))
        };
        let _timeout = scheduler.schedule_timeout(Duration::from_secs(1), observe());
        let _interval = scheduler.schedule_interval(Duration::from_secs(1), observe());

        // The spawned tasks first run after 900 ms of their delay has elapsed.
        tokio::time::advance(Duration::from_millis(900)).await;
        scheduler.sleep(Duration::from_millis(200)).await;
        assert_eq!(*times.borrow(), [Duration::from_secs(1); 2]);
    });
}

#[test]
fn should_not_run_a_dropped_timer() {
    LocalRuntime::run(async {
        let scheduler = TokioScheduler::new();
        let has_fired = Rc::new(RefCell::new(false));
        let timer = {
            let has_fired = Rc::clone(&has_fired);

            scheduler.schedule_timeout(
                Duration::from_secs(1),
                Box::new(move || *has_fired.borrow_mut() = true),
            )
        };

        drop(timer);
        scheduler.sleep(Duration::from_secs(2)).await;

        assert!(!*has_fired.borrow());
    });
}
