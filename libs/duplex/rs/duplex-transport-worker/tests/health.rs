use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_test_support::local::LocalRuntime;
use duplex_transport_worker::process::ProcessError;

use crate::support::process::health::DrivenHealthChecks;
use crate::support::process::protocol::work_client::{Block, ParentChannel};
use crate::support::process::worker::TestWorker;

#[test]
fn should_stay_healthy_while_a_handler_thread_blocks() {
    LocalRuntime::run(async {
        let (process, channel, mut line_receiver) =
            TestWorker::spawn_with_stderr_lines(DrivenHealthChecks::options());
        let mut health_checks = DrivenHealthChecks::attach(&channel);
        let _call = channel
            .send_block(&Block {
                milliseconds: 0,
                on_handler_thread: true,
            })
            .expect("the call is sent");

        assert_eq!(line_receiver.recv().await.as_deref(), Some("block"));

        health_checks
            .verify_recoveries_beyond_close_threshold()
            .await;

        assert!(channel.connection().is_some(), "the connection stays open");

        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
    });
}

#[test]
fn should_close_a_connection_whose_handler_blocks_its_transport() {
    LocalRuntime::run(async {
        let (process, channel, mut line_receiver) =
            TestWorker::spawn_with_stderr_lines(DrivenHealthChecks::options());
        let health_checks = DrivenHealthChecks::attach(&channel);
        let call = channel
            .send_block(&Block {
                milliseconds: 0,
                on_handler_thread: false,
            })
            .expect("the call is sent");

        assert_eq!(line_receiver.recv().await.as_deref(), Some("block"));

        health_checks.miss_until_closed().await;

        let error = call
            .await
            .expect_err("the health checks close the connection");

        assert_eq!(
            error,
            duplex_transport::Error::ChannelEnd(ErrorCode::Timeout)
        );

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
    LocalRuntime::run(async {
        let (process, channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());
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
