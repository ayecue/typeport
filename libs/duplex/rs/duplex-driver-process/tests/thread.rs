use std::io;
use std::process::Stdio;
use std::time::{Duration, Instant};

use duplex_core::ChannelOptions;
use duplex_driver_process::{Process, ProcessThread, StderrMode};
use duplex_tokio::CallError;

use crate::support::protocol::work_client::{Count, LastCount, ParentChannel, Relay, RelayReport};
use crate::support::worker::TestWorker;

#[test]
fn should_call_a_worker_on_its_thread_from_any_thread() {
    let thread = TestWorker::command()
        .spawn_on_thread("thread", |process| {
            TestWorker::open(process, ChannelOptions::default())
        })
        .expect("the worker starts");
    let report = thread.caller().call_sync(|state| async move {
        state
            .1
            .send_relay(&Relay { count: 3 })
            .expect("the call is sent")
            .await
    });

    assert_eq!(
        report,
        Ok(Ok(RelayReport {
            items: vec![1, 2, 3],
            end: 6,
        }))
    );

    let exit = thread
        .stop(Duration::from_secs(5))
        .expect("the worker stops");

    assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
    assert_eq!(thread.exit().map(Result::ok), Some(Some(exit)));
}

#[test]
fn should_call_a_worker_the_host_started_itself_on_its_thread() {
    let thread = ProcessThread::start("parts", || {
        let mut child = tokio::process::Command::new(TestWorker::path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(io::Error::other(
                "the worker's standard streams aren't piped",
            ));
        };
        let process = Process::from_parts(
            child,
            stdout,
            stdin,
            Some(Box::new(stderr)),
            StderrMode::default(),
        );
        let channel = TestWorker::open(&process, ChannelOptions::default());

        Ok((process, channel))
    })
    .expect("the worker starts");
    let report = thread.caller().call_sync(|state| async move {
        state
            .1
            .send_relay(&Relay { count: 2 })
            .expect("the call is sent")
            .await
    });

    assert_eq!(
        report,
        Ok(Ok(RelayReport {
            items: vec![1, 2],
            end: 3,
        }))
    );

    let exit = thread
        .stop(Duration::from_secs(5))
        .expect("the worker stops");

    assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
}

#[test]
fn should_return_the_error_of_a_failed_setup() {
    let error = ProcessThread::<()>::start("refused", || {
        Err(io::Error::other("the host refuses the worker"))
    })
    .err()
    .expect("the setup fails");

    assert_eq!(error.to_string(), "the host refuses the worker");
}

#[test]
fn should_refuse_a_blocking_call_on_a_runtime_thread() {
    let thread = TestWorker::command()
        .spawn_on_thread("refusal", |process| {
            TestWorker::open(process, ChannelOptions::default())
        })
        .expect("the worker starts");
    let outcome = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("Tokio's runtime builds")
        .block_on(async { thread.caller().call_sync(|_| async {}) });

    assert_eq!(outcome, Err(CallError::WouldBlock));
}

#[test]
fn should_hold_a_streamed_call_within_its_buffers_and_window_while_the_caller_pauses() {
    const RECEIVE_COUNT: usize = 10;
    const CALLER_BUFFER: usize = 2;
    const SENDER_BUFFER: u32 = 4;

    let thread = TestWorker::command()
        .spawn_on_thread("backpressure", |process| {
            TestWorker::open(process, ChannelOptions::default())
        })
        .expect("the worker starts");
    let caller = thread.caller();
    let mut numbers = caller.call_stream(CALLER_BUFFER, |state, sink| async move {
        let mut numbers = state
            .1
            .send_count(&Count { to: 100_000 })
            .map_err(|error| error.to_string())?;

        while let Some(number) = numbers.next().await {
            sink.send(number.map_err(|error| error.to_string())?)
                .await
                .map_err(|error| error.to_string())?;
        }

        Ok::<_, String>(())
    });
    let first_numbers: Vec<_> = (&mut numbers).take(RECEIVE_COUNT).collect();
    let read_count_report = || {
        caller
            .call_sync(|state| async move {
                state
                    .1
                    .send_last_count(&LastCount {})
                    .expect("the call is sent")
                    .await
                    .expect("the worker responds")
            })
            .expect("the call completes")
    };

    assert_eq!(first_numbers, (1..=10).collect::<Vec<_>>());
    std::thread::sleep(Duration::from_millis(300));

    let pause_report = read_count_report();
    let window = duplex_core::DEFAULT_STREAM_WINDOW;
    let send_limit = u32::try_from(RECEIVE_COUNT + CALLER_BUFFER).expect("a small count")
        + SENDER_BUFFER
        + window
        + 2;

    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        read_count_report(),
        pause_report,
        "the worker waits while the caller pauses"
    );
    assert!(
        pause_report.last_item <= send_limit,
        "{pause_report:?} past {send_limit}"
    );
    assert!(!pause_report.has_cancellation);

    drop(numbers);

    let deadline = Instant::now() + Duration::from_secs(5);

    while !read_count_report().has_cancellation {
        assert!(
            Instant::now() < deadline,
            "the worker sees the cancellation"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
