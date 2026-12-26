use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_test_support::local::LocalRuntime;

use crate::support::process::protocol::work_client::{ParentChannel, Print};
use crate::support::process::worker::TestWorker;

#[test]
fn should_keep_the_protocol_intact_when_the_worker_prints_to_standard_output() {
    LocalRuntime::run(async {
        let (process, channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());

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
