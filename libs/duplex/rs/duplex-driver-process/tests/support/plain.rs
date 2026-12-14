use std::time::Duration;

use duplex_driver_process::{Command, PlainProcess};
use tokio::sync::mpsc;

use super::worker::TestWorker;

pub struct TestPlain {
    lines: mpsc::UnboundedReceiver<String>,
}

impl TestPlain {
    const LINE_WAIT: Duration = Duration::from_secs(10);

    /// `mode` is one of the test worker's plain modes: `output`, `environment`, `spawn` or `window`.
    pub fn create_command(mode: &str) -> Command {
        TestWorker::command().args(["plain", mode])
    }

    pub fn spawn(command: Command) -> (PlainProcess, Self) {
        let (lines, receiver) = mpsc::unbounded_channel();
        let process = command
            .spawn_plain(move |line| {
                let _ = lines.send(line.to_owned());
            })
            .expect("the plain process starts");

        (process, Self { lines: receiver })
    }

    pub async fn next_line(&mut self) -> String {
        tokio::time::timeout(Self::LINE_WAIT, self.lines.recv())
            .await
            .expect("the plain process writes a line in time")
            .expect("the plain process's output continues")
    }

    pub async fn read_all(mut self, process: &PlainProcess) -> Vec<String> {
        process.wait_output().await;

        let mut lines = Vec::new();

        while let Ok(line) = self.lines.try_recv() {
            lines.push(line);
        }

        lines
    }
}
