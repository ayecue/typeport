use std::time::Duration;

use duplex_core::ChannelOptions;
use duplex_test_support::local::run_local;

use crate::support::protocol::work_client::{ParentChannel, Print};
use crate::support::window::WindowReport;
use crate::support::worker::TestWorker;

#[test]
fn should_start_a_worker_without_a_console_window() {
    run_local(async {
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
    run_local(async {
        let default_report = WindowReport::collect(false).await;
        let hidden_report = WindowReport::collect(true).await;

        assert_eq!(default_report, hidden_report);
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
