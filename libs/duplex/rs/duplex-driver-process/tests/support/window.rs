use std::process::ExitStatus;
use std::time::Duration;

use duplex_core::ChannelOptions;

use super::protocol::work_client::{ParentChannel, Print};
use super::worker::TestWorker;

#[derive(Debug, PartialEq, Eq)]
pub struct WindowReport {
    pub stderr: String,
    pub response: String,
    pub status: Option<ExitStatus>,
}

impl WindowReport {
    pub async fn collect(is_window_hidden: bool) -> Self {
        let process = TestWorker::command()
            .env("WORK_WINDOW", "report")
            .hide_window(is_window_hidden)
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let response = channel
            .send_print(&Print {
                text: "through the pipes".into(),
            })
            .expect("the call is sent")
            .await
            .expect("the worker responds");
        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        process.wait_stderr().await;

        Self {
            stderr: process.stderr_tail(),
            response,
            status: exit.status,
        }
    }
}
