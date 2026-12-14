use duplex_core::{ChannelOptions, ErrorCode};
use duplex_driver_process::ProcessError;
use duplex_test_support::local::run_local;

use crate::support::protocol::work_client::{Abort, Exit, Panic, ParentChannel};
use crate::support::worker::TestWorker;

#[test]
fn should_report_the_exit_status_of_a_worker_that_exits_during_a_call() {
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let error = channel
            .send_exit(&Exit { exit_code: 3 })
            .expect("the call is sent")
            .await
            .expect_err("the worker exits before it responds");

        assert_eq!(
            error,
            duplex_core::Error::ChannelEnd(ErrorCode::ConnectionLoss)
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
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
