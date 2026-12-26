use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::AsyncRead;
use tokio::sync::{mpsc, oneshot};
use tokio::task;

use super::supervisor::KillReply;
use super::{Exit, ProcessState, Supervisor};
use crate::process::host::streams::{StderrMode, StderrReader};

/// Dropping kills the child and, with a process tree, the tree.
pub(in crate::process::host) struct Lifecycle {
    state: Arc<ProcessState>,
    kill_requests: mpsc::UnboundedSender<KillReply>,
    id: Option<u32>,
    diagnostics: Option<task::AbortHandle>,
    exit_wait: Duration,
}

impl Lifecycle {
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub(in crate::process::host) fn start(
        supervisor: Supervisor,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        exit_wait: Duration,
    ) -> Self {
        let start = Instant::now();
        let state = Arc::new(ProcessState::default());
        let (kill_requests, kill_receiver) = mpsc::unbounded_channel();
        let id = supervisor.id();

        let diagnostics = if let (Some(stderr), StderrMode::Capture { tail, lines }) =
            (stderr, stderr_mode)
        {
            Some(
                task::spawn_local(StderrReader::new(tail, lines, Arc::clone(&state)).read(stderr))
                    .abort_handle(),
            )
        } else {
            state.end_stderr();

            None
        };

        task::spawn_local(supervisor.supervise(kill_receiver, Arc::clone(&state), start));

        Self {
            state,
            kill_requests,
            id,
            diagnostics,
            exit_wait,
        }
    }

    pub(in crate::process::host) fn state(&self) -> &Arc<ProcessState> {
        &self.state
    }

    pub(in crate::process::host) fn id(&self) -> Option<u32> {
        self.exit().is_none().then_some(self.id).flatten()
    }

    pub(in crate::process::host) fn exit_wait(&self) -> Duration {
        self.exit_wait
    }

    pub(in crate::process::host) fn stderr_tail(&self) -> String {
        self.state.stderr_tail()
    }

    pub(in crate::process::host) fn exit(&self) -> Option<io::Result<Exit>> {
        self.state.exit()
    }

    pub(in crate::process::host) async fn wait(&self) -> io::Result<Exit> {
        self.state.wait_exit().await
    }

    pub(in crate::process::host) async fn wait_stderr(&self) {
        self.state.wait_stderr_end().await;
    }

    pub(in crate::process::host) async fn kill(&self) -> io::Result<Exit> {
        let (reply, outcome) = oneshot::channel();

        if self.kill_requests.send(reply).is_ok()
            && let Ok(outcome) = outcome.await
        {
            outcome?;
        }

        tokio::time::timeout(self.exit_wait, self.wait())
            .await
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the process didn't exit within {:?} of its kill",
                        self.exit_wait
                    ),
                )
            })?
    }
}

impl Drop for Lifecycle {
    fn drop(&mut self) {
        if let Some(reader) = self.diagnostics.take() {
            reader.abort();
        }
    }
}
