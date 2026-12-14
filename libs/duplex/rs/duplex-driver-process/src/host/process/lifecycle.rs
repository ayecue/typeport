use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::AsyncRead;
use tokio::sync::{mpsc, oneshot};
use tokio::task;

use super::child::Child;
use super::exit::Exit;
use super::state::ProcessState;
use super::supervisor::{KillReply, Supervisor};
use super::tree::ProcessTree;
use crate::host::stderr::{StderrMode, StderrReader};

/// Dropping kills the child and, with a process tree, the tree.
pub(super) struct Lifecycle {
    state: Arc<ProcessState>,
    kill_requests: mpsc::UnboundedSender<KillReply>,
    id: Option<u32>,
    exit_wait: Duration,
}

impl Lifecycle {
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub(super) fn start(
        child: Box<dyn Child>,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        tree: Option<ProcessTree>,
        exit_wait: Duration,
    ) -> Self {
        let start = Instant::now();
        let state = Arc::new(ProcessState::default());
        let (kill_requests, kill_receiver) = mpsc::unbounded_channel();
        let id = child.id();

        if let (Some(stderr), StderrMode::Capture { tail, lines }) = (stderr, stderr_mode) {
            task::spawn_local(StderrReader::new(tail, lines, Arc::clone(&state)).read(stderr));
        } else {
            state.end_stderr();
        }

        task::spawn_local(Supervisor::new(child, tree).supervise(
            kill_receiver,
            Arc::clone(&state),
            start,
        ));

        Self {
            state,
            kill_requests,
            id,
            exit_wait,
        }
    }

    pub(super) fn state(&self) -> &Arc<ProcessState> {
        &self.state
    }

    pub(super) fn id(&self) -> Option<u32> {
        self.id
    }

    pub(super) fn exit_wait(&self) -> Duration {
        self.exit_wait
    }

    pub(super) fn stderr_tail(&self) -> String {
        self.state.stderr_tail()
    }

    pub(super) fn exit(&self) -> Option<io::Result<Exit>> {
        self.state.exit()
    }

    pub(super) async fn wait(&self) -> io::Result<Exit> {
        self.state.wait_exit().await
    }

    pub(super) async fn wait_stderr(&self) {
        self.state.wait_stderr_end().await;
    }

    pub(super) async fn kill(&self) -> io::Result<Exit> {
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
