use std::io;
use std::sync::mpsc;
use std::time::Duration;

use duplex_tokio::{CallError, LocalThread, ThreadEnd};

use crate::support::counter::Counter;

#[test]
fn should_run_calls_on_its_thread_with_its_state() {
    let thread = LocalThread::start("counter", || Ok(Counter::new())).expect("the thread starts");
    let caller = thread.caller();
    let first = caller.call_sync(|counter| async move { counter.increment() });
    let second = caller.call_sync(|counter| async move {
        (
            counter.increment(),
            std::thread::current().name().map(str::to_owned),
        )
    });

    assert_eq!(first, Ok(1));
    assert_eq!(second, Ok((2, Some("counter".to_owned()))));
}

#[test]
fn should_return_the_error_of_its_setup() {
    let error = LocalThread::<Counter>::start("refused", || {
        Err(io::Error::new(io::ErrorKind::NotFound, "no state"))
    })
    .err()
    .expect("the setup fails");

    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(error.to_string(), "no state");
}

#[test]
fn should_name_the_thread_whose_setup_panics() {
    let error = LocalThread::<Counter>::start("broken", || panic!("the setup panics"))
        .err()
        .expect("the setup fails");

    assert_eq!(
        error.to_string(),
        "the thread broken panicked while it set up its state"
    );
}

#[test]
fn should_drop_its_state_on_its_thread_and_fail_later_calls_once_dropped() {
    let (drop_report, drop_reports) = mpsc::channel();
    let thread = LocalThread::start("dropped", move || {
        Ok(Counter::with_drop_report(drop_report))
    })
    .expect("the thread starts");
    let caller = thread.caller();
    let thread_id = caller
        .call_sync(|_| async { std::thread::current().id() })
        .expect("the call completes");

    drop(thread);

    assert_eq!(
        drop_reports.recv_timeout(Duration::from_secs(5)),
        Ok(thread_id)
    );
    assert_eq!(
        caller.call_sync(|counter| async move { counter.increment() }),
        Err(CallError::ThreadEnd)
    );
}

#[test]
fn should_fail_a_call_in_progress_when_dropped() {
    let thread = LocalThread::start("stopped", || Ok(Counter::new())).expect("the thread starts");
    let caller = thread.caller();
    let (start_report, start_reports) = mpsc::channel();
    let call = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("Tokio's runtime builds")
            .block_on(caller.call(move |_| async move {
                let _ = start_report.send(());

                std::future::pending::<()>().await;
            }))
    });

    start_reports
        .recv_timeout(Duration::from_secs(5))
        .expect("the call starts");
    drop(thread);

    assert_eq!(call.join().expect("the caller ends"), Err(ThreadEnd));
}
