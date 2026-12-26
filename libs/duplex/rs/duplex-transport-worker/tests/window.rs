use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_test_support::local::LocalRuntime;

use crate::support::process::protocol::work_client::{ParentChannel, Print};
use crate::support::process::window::WindowReport;
use crate::support::process::worker::TestWorker;

#[test]
fn should_start_a_worker_without_a_console_window() {
    LocalRuntime::run(async {
        let report = WindowReport::collect(true).await;

        assert!(
            report.status.is_some_and(|status| status.success()),
            "{report:?}"
        );
        assert_eq!(report.stderr.lines().next(), Some("console window: absent"));
    });
}

#[cfg(not(windows))]
#[test]
fn should_start_the_same_worker_with_or_without_a_hidden_window() {
    LocalRuntime::run(async {
        let default_report = WindowReport::collect(false).await;
        let hidden_report = WindowReport::collect(true).await;

        assert_eq!(default_report, hidden_report);
    });
}

#[test]
fn should_connect_to_a_worker_without_a_console_window() {
    LocalRuntime::run(async {
        let (process, channel) = TestWorker::start(
            TestWorker::command().hide_window(true),
            ChannelOptions::default(),
        );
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
