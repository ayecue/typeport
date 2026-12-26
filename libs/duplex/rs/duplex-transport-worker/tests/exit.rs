use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_test_support::local::LocalRuntime;
use duplex_transport_worker::process::ProcessError;

use crate::support::process::protocol::work_client::{
    Abort, Block, Exit, Panic, ParentChannel, WorkFailure,
};
use crate::support::process::worker::TestWorker;

#[test]
fn should_report_the_exit_status_of_a_worker_that_exits_during_a_call() {
    LocalRuntime::run(async {
        let (process, channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());
        let error = channel
            .send_exit(&Exit { exit_code: 3 })
            .expect("the call is sent")
            .await
            .expect_err("the worker exits before it responds");

        assert_eq!(
            error,
            duplex_transport::Error::ChannelEnd(ErrorCode::ConnectionLoss)
        );

        let explanation = process.explain(error).await;
        let ProcessError::Exit { exit, .. } = &explanation else {
            panic!("the worker exited: {explanation}");
        };

        assert_eq!(exit.status.and_then(|status| status.code()), Some(3));
        assert!(!exit.is_kill);
        assert!(
            explanation.to_string().contains("exit status: 3")
                || explanation.to_string().contains("exit code: 3"),
            "{explanation}"
        );
    });
}

#[test]
fn should_report_a_worker_that_aborts_during_a_call() {
    LocalRuntime::run(async {
        let (process, channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());
        let error = channel
            .send_abort(&Abort {})
            .expect("the call is sent")
            .await
            .expect_err("the worker aborts before it responds");
        let explanation = process.explain(error).await;
        let ProcessError::Exit { exit, .. } = &explanation else {
            panic!("the worker exited: {explanation}");
        };
        let status = exit.status.expect("a process has an exit status");

        assert!(!status.success(), "{status}");
        assert!(!exit.is_kill);
    });
}

#[test]
fn should_exit_with_101_and_report_the_panic_of_a_handler() {
    LocalRuntime::run(async {
        let (process, channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());
        let error = channel
            .send_panic(&Panic {
                on_handler_thread: false,
            })
            .expect("the call is sent")
            .await
            .expect_err("the worker exits on the panic");
        let explanation = process.explain(error).await;
        let ProcessError::Exit {
            exit, stderr_tail, ..
        } = &explanation
        else {
            panic!("the worker exited: {explanation}");
        };

        assert_eq!(exit.status.and_then(|status| status.code()), Some(101));
        assert!(
            stderr_tail.contains("the worker panics on the transport's thread"),
            "{stderr_tail}"
        );
        assert!(
            explanation.to_string().contains("its error output:"),
            "{explanation}"
        );
    });
}

#[test]
fn should_continue_after_a_panic_that_its_policy_lets_the_program_catch() {
    LocalRuntime::run(async {
        let (process, channel) = TestWorker::start(
            TestWorker::command().set_env("WORK_PANIC", "continue"),
            ChannelOptions::default(),
        );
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

        assert_eq!(
            failure,
            Err(duplex_transport::Error::Failure(WorkFailure::Panic))
        );
        assert_eq!(call_count, Ok(1));
        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}
