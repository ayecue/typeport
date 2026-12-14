use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio::task;

use super::child::Child;
use super::exit::Exit;
use super::lifecycle::Lifecycle;
use super::tree::ProcessTree;
use crate::host::line_buffer::LineBuffer;
use crate::host::stderr::StderrMode;

/// A process without a duplex transport, whose standard output lines go to a callback. Dropping kills the process
/// and, with `Command::kill_tree`, its process tree.
pub struct PlainProcess {
    lifecycle: Lifecycle,
    stdout_end: watch::Receiver<bool>,
}

impl PlainProcess {
    const CHUNK: usize = 4096;

    pub(super) fn start(
        child: Box<dyn Child>,
        stdout: impl AsyncRead + Unpin + 'static,
        lines: impl FnMut(&str) + 'static,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        tree: Option<ProcessTree>,
        exit_wait: Duration,
    ) -> Self {
        let (stdout_end_signal, stdout_end) = watch::channel(false);

        task::spawn_local(Self::read_stdout(
            stdout,
            LineBuffer::new(lines),
            stdout_end_signal,
        ));

        Self {
            lifecycle: Lifecycle::start(child, stderr, stderr_mode, tree, exit_wait),
            stdout_end,
        }
    }

    /// `None` after the process is reaped.
    pub fn id(&self) -> Option<u32> {
        self.lifecycle.id()
    }

    /// Starts at a UTF-8 character boundary.
    pub fn stderr_tail(&self) -> String {
        self.lifecycle.stderr_tail()
    }

    /// `None` while the process runs.
    pub fn exit(&self) -> Option<io::Result<Exit>> {
        self.lifecycle.exit()
    }

    pub async fn wait(&self) -> io::Result<Exit> {
        self.lifecycle.wait().await
    }

    /// Also waits for processes that inherit standard output or captured standard error to close them.
    pub async fn wait_output(&self) {
        let mut stdout_end = self.stdout_end.clone();
        let _ = stdout_end.wait_for(|is_end| *is_end).await;

        self.lifecycle.wait_stderr().await;
    }

    pub async fn kill(&self) -> io::Result<Exit> {
        self.lifecycle.kill().await
    }

    async fn read_stdout(
        mut stdout: impl AsyncRead + Unpin,
        mut lines: LineBuffer<impl FnMut(&str)>,
        end_signal: watch::Sender<bool>,
    ) {
        let mut buffer = vec![0; Self::CHUNK];

        loop {
            match stdout.read(&mut buffer).await {
                Ok(0) => break,
                Ok(count) => lines.push(&buffer[..count]),
                Err(error) => {
                    lines.end();
                    lines.push(format!("[the output can't be read: {error}]").as_bytes());

                    break;
                }
            }
        }

        lines.end();
        end_signal.send_replace(true);
    }
}
