use std::future::Future;
use std::rc::Rc;
use std::sync::mpsc;
use std::task::{Context, Waker};
use std::time::Duration;

use duplex_tokio::{CallError, Cancellation, LocalCaller, LocalThread};
use tokio::sync::oneshot;
use tokio::task::LocalSet;

use crate::support::counter::Counter;
use crate::support::drop_signal::DropSignal;

#[test]
fn should_refuse_a_blocking_call_inside_a_runtime() {
    let thread = LocalThread::start("refusal", || Ok(Counter::new())).expect("the thread starts");
    let caller = thread.caller();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("Tokio's runtime builds");
    let outcome =
        runtime.block_on(async { caller.call_sync(|counter| async move { counter.increment() }) });
    let mut stream = runtime
        .block_on(async { caller.call_stream(1, |_, writer| async move { writer.send(1).await }) });

    assert_eq!(outcome, Err(CallError::WouldBlock));
    assert_eq!(
        runtime.block_on(async { stream.receive_sync() }),
        Err(CallError::WouldBlock)
    );
    assert_eq!(runtime.block_on(async { stream.next() }), None);
    assert_eq!(stream.collect::<Vec<_>>(), [1]);
}

#[test]
fn should_stream_items_and_then_the_output() {
    let thread = LocalThread::start("stream", || Ok(Counter::new())).expect("the thread starts");
    let mut stream = thread
        .caller()
        .call_stream(2, |counter, writer| async move {
            for _ in 0..5 {
                writer.send(counter.increment()).await?;
            }

            Ok::<_, Cancellation>(counter.count.get() * 10)
        });

    assert_eq!((&mut stream).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    assert_eq!(stream.finish_sync(), Ok(Ok(50)));
}

#[test]
fn should_apply_backpressure_while_the_caller_pauses() {
    let thread = LocalThread::start("paused", || Ok(Counter::new())).expect("the thread starts");
    let (send_report, send_reports) = mpsc::channel();
    let mut stream = thread.caller().call_stream(3, move |_, writer| async move {
        for item in 0..100 {
            writer.send(item).await?;

            let _ = send_report.send(item);
        }

        Ok::<_, Cancellation>(())
    });

    for _ in 0..3 {
        send_reports
            .recv_timeout(Duration::from_secs(5))
            .expect("the job fills the buffer");
    }

    assert_eq!(
        send_reports.recv_timeout(Duration::from_millis(100)),
        Err(mpsc::RecvTimeoutError::Timeout),
        "the job waits once the buffer is full"
    );
    assert_eq!(stream.next(), Some(0));
    assert_eq!(
        send_reports.recv_timeout(Duration::from_secs(5)),
        Ok(3),
        "one received item makes room for one more"
    );
    assert_eq!(stream.finish_sync(), Ok(Ok(())));
}

#[test]
fn should_drop_the_job_when_the_caller_drops_the_stream() {
    let thread = LocalThread::start("cancel", || Ok(Counter::new())).expect("the thread starts");
    let (drop_report, drop_reports) = mpsc::channel();
    let (start_report, start_reports) = mpsc::channel();
    let stream = thread.caller().call_stream(1, move |_, writer| async move {
        let _signal = DropSignal(Some(drop_report));

        writer.send(1).await?;

        let _ = start_report.send(());

        std::future::pending::<()>().await;

        Ok::<_, Cancellation>(())
    });

    start_reports
        .recv_timeout(Duration::from_secs(5))
        .expect("the job sends its item");
    drop(stream);

    assert_eq!(drop_reports.recv_timeout(Duration::from_secs(5)), Ok(()));
}

#[test]
fn should_cancel_the_sink_of_a_dropped_stream() {
    let thread = LocalThread::start("writer", || Ok(Counter::new())).expect("the thread starts");
    let (drop_report, drop_reports) = mpsc::channel();
    let (outcome_sender, outcome) = mpsc::channel();
    let mut stream = thread.caller().call_stream(1, move |_, writer| async move {
        let _ = writer.send(1).await;

        drop_reports
            .recv_timeout(Duration::from_secs(5))
            .expect("the caller drops the stream");

        let _ = outcome_sender.send((writer.is_cancelled(), writer.send(2).await));
    });

    assert_eq!(stream.next(), Some(1));
    drop(stream);
    drop_report.send(()).expect("the job waits for the drop");

    assert_eq!(
        outcome.recv_timeout(Duration::from_secs(5)),
        Ok((true, Err(Cancellation)))
    );
}

#[test]
fn should_not_resume_the_job_of_a_dropped_stream() {
    let thread = LocalThread::start("resume", || Ok(Counter::new())).expect("the thread starts");
    let (drop_report, drop_reports) = mpsc::channel();
    let (resumption, resumption_receiver) = oneshot::channel::<()>();
    let (resume_report, resume_reports) = mpsc::channel();
    let mut stream = thread.caller().call_stream(1, move |_, writer| async move {
        let _signal = DropSignal(Some(drop_report));

        writer.send(1).await?;

        let _ = resumption_receiver.await;
        let _ = resume_report.send(());

        Ok::<_, Cancellation>(())
    });

    assert_eq!(stream.next(), Some(1));
    // The thread runs one job at a time, so the next job's output means the stream's job awaits its resumption.
    assert_eq!(thread.caller().call_sync(|_| async {}), Ok(()));
    drop(stream);

    let _ = resumption.send(());

    assert_eq!(drop_reports.recv_timeout(Duration::from_secs(5)), Ok(()));
    assert_eq!(
        resume_reports.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn should_not_resume_the_job_of_a_dropped_call() {
    let thread = LocalThread::start("resume", || Ok(Counter::new())).expect("the thread starts");
    let caller = thread.caller();
    let (drop_report, drop_reports) = mpsc::channel();
    let (resumption, resumption_receiver) = oneshot::channel::<()>();
    let (resume_report, resume_reports) = mpsc::channel();
    let mut call = Box::pin(caller.call(move |_| async move {
        let _signal = DropSignal(Some(drop_report));

        let _ = resumption_receiver.await;
        let _ = resume_report.send(());
    }));

    assert!(
        call.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    // The thread runs one job at a time, so the next job's output means the call's job awaits its resumption.
    assert_eq!(caller.call_sync(|_| async {}), Ok(()));
    drop(call);

    let _ = resumption.send(());

    assert_eq!(drop_reports.recv_timeout(Duration::from_secs(5)), Ok(()));
    assert_eq!(
        resume_reports.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn should_discard_unreceived_items_when_it_finishes() {
    let thread = LocalThread::start("finish", || Ok(Counter::new())).expect("the thread starts");
    let mut stream = thread.caller().call_stream(1, |_, writer| async move {
        for item in 0..10 {
            writer.send(item).await?;
        }

        Ok::<_, Cancellation>("done")
    });

    assert_eq!(stream.next(), Some(0));
    assert_eq!(stream.finish_sync(), Ok(Ok("done")));
}

#[test]
fn should_serve_a_state_on_the_current_local_set() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("Tokio's runtime builds");
    let outcomes = LocalSet::new().block_on(&runtime, async {
        let caller = LocalCaller::serve(Counter::new());
        let sync_caller = caller.clone();
        let sync_call = std::thread::spawn(move || {
            sync_caller.call_sync(|counter: Rc<Counter>| async move { counter.increment() })
        });

        while !sync_call.is_finished() {
            tokio::task::yield_now().await;
        }

        let first = sync_call.join().expect("the blocking caller ends");
        let second = caller
            .call(|counter| async move { counter.increment() })
            .await;

        (first, second)
    });

    assert_eq!(outcomes, (Ok(1), Ok(2)));
}
