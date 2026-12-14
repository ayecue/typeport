use std::time::Duration;

use duplex_core::ChannelOptions;
use duplex_test_support::local::run_local;

use crate::support::protocol::work_client::{ParentChannel, Print};
use crate::support::worker::TestWorker;

#[test]
fn should_keep_the_protocol_intact_when_the_worker_prints_to_standard_output() {
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());

        for text in ["a stray line", "another stray line"] {
            let response = channel
                .send_print(&Print { text: text.into() })
                .expect("the call is sent")
                .await;

            assert_eq!(response.as_deref(), Ok(text));
        }

        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");
        process.wait_stderr().await;

        assert_eq!(process.stderr_tail(), "a stray line\nanother stray line\n");
    });
}
