use std::time::{Duration, Instant};

use duplex_core::{ChannelOptions, ErrorCode};
use duplex_driver_process::ProcessError;
use duplex_test_support::local::run_local;

use crate::support::protocol::work_client::{Block, ParentChannel};
use crate::support::worker::TestWorker;

#[test]
fn should_stay_healthy_while_a_handler_thread_blocks() {
    run_local(async {
        let process = TestWorker::command_with_health_checks()
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, TestWorker::health_check_options());
        let block = TestWorker::CLOSE_WINDOW * 10;
        let start = Instant::now();
        let call_count = channel
            .send_block(&Block {
                milliseconds: u32::try_from(block.as_millis()).expect("a short block"),
                on_handler_thread: true,
            })
            .expect("the call is sent")
            .await;

        assert_eq!(call_count, Ok(1));
        assert!(start.elapsed() >= block);
        assert!(channel.connection().is_some(), "the connection stays open");

        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}

#[test]
fn should_close_a_connection_whose_handler_blocks_its_transport() {
    run_local(async {
        let process = TestWorker::command_with_health_checks()
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, TestWorker::health_check_options());
        let error = channel
            .send_block(&Block {
                milliseconds: 0,
                on_handler_thread: false,
            })
            .expect("the call is sent")
            .await
            .expect_err("the health checks close the connection");

        assert_eq!(error, duplex_core::Error::ChannelEnd(ErrorCode::Timeout));

        let explanation = process.explain(error).await;

        assert!(
            matches!(explanation, ProcessError::Unhealthy(_)),
            "{explanation}"
        );
        assert!(
            process
                .stop(Duration::from_millis(100))
                .await
                .expect("the worker stops")
                .is_kill
        );
    });
}

#[test]
#[ignore = "takes 30 s"]
fn should_stay_healthy_while_a_handler_thread_blocks_for_30_seconds() {
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let call_count = channel
            .send_block(&Block {
                milliseconds: 30_000,
                on_handler_thread: true,
            })
            .expect("the call is sent")
            .await;

        assert_eq!(call_count, Ok(1));
        assert!(channel.connection().is_some(), "the connection stays open");
        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}
