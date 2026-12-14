use std::convert::Infallible;
use std::time::Duration;

use duplex_core::{ChannelOptions, Error};
use duplex_driver_process::{HandlerError, StderrMode};
use duplex_test_support::local::run_local;
use tokio::sync::mpsc;

use crate::support::protocol::work_client::{Block, Panic, ParentChannel, WorkFailure};
use crate::support::worker::TestWorker;

#[test]
fn should_fail_a_call_whose_handler_thread_panics_and_run_the_next_one() {
    run_local(async {
        let process = TestWorker::command()
            .env("WORK_PANIC", "continue")
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let failure = channel
            .send_panic(&Panic {
                on_handler_thread: true,
            })
            .expect("the call is sent")
            .await;
        let call_count = channel
            .send_block(&Block {
                milliseconds: 1,
                on_handler_thread: true,
            })
            .expect("the call is sent")
            .await;

        assert_eq!(failure, Err(Error::Failure(WorkFailure::Panic)));
        assert_eq!(call_count, Ok(1));
        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}

#[test]
fn should_skip_a_waiting_call_that_its_caller_cancelled() {
    run_local(async {
        let (lines, mut line_receiver) = mpsc::unbounded_channel();
        let process = TestWorker::command()
            .stderr(StderrMode::lines(move |line| {
                let _ = lines.send(line.to_owned());
            }))
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let first_call = channel
            .send_block(&Block {
                milliseconds: 300,
                on_handler_thread: true,
            })
            .expect("the call is sent");

        assert_eq!(line_receiver.recv().await.as_deref(), Some("block"));

        let second_call = channel
            .send_block(&Block {
                milliseconds: 1,
                on_handler_thread: true,
            })
            .expect("the call is sent");

        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(second_call);

        assert_eq!(first_call.await, Ok(1));
        assert_eq!(
            channel
                .send_block(&Block {
                    milliseconds: 1,
                    on_handler_thread: true,
                })
                .expect("the call is sent")
                .await,
            Ok(2),
            "the cancelled call doesn't run"
        );
        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}

#[test]
fn should_reject_a_call_without_a_declared_failure_when_its_handler_fails() {
    for error in [
        HandlerError::Panic("a panic".to_owned()),
        HandlerError::ThreadEnd,
    ] {
        assert_eq!(Infallible::try_from(error.clone()), Err(error));
    }
}
