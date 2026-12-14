use std::time::Duration;

use duplex_core::ChannelOptions;
use duplex_test_support::local::run_local;

use crate::support::plain::TestPlain;
use crate::support::protocol::work_client::{ParentChannel, Print};
use crate::support::worker::TestWorker;

#[test]
fn should_start_a_plain_process_without_a_console_window() {
    run_local(async {
        let (process, output) =
            TestPlain::spawn(TestPlain::create_command("window").hide_window(true));
        let exit = process.wait().await.expect("the plain process exits");

        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
        assert_eq!(output.read_all(&process).await, ["console window: absent"]);
    });
}

#[cfg(not(windows))]
#[test]
fn should_start_the_same_plain_process_with_or_without_a_hidden_window() {
    run_local(async {
        let mut outputs = Vec::new();

        for is_window_hidden in [false, true] {
            let (process, output) =
                TestPlain::spawn(TestPlain::create_command("output").hide_window(is_window_hidden));
            let exit = process.wait().await.expect("the plain process exits");

            outputs.push((exit.status, output.read_all(&process).await));
        }

        assert_eq!(outputs[0], outputs[1]);
    });
}

#[test]
fn should_connect_to_a_worker_without_a_console_window() {
    run_local(async {
        let process = TestWorker::command()
            .hide_window(true)
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let text = channel
            .send_print(&Print {
                text: "through the pipes".into(),
            })
            .expect("the call is sent")
            .await
            .expect("the worker responds");

        assert_eq!(text, "through the pipes");

        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
    });
}
