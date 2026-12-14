use std::io;
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{mpsc, oneshot};

use super::child::Child;
use super::exit::Exit;
use super::state::ProcessState;
use super::tree::ProcessTree;

pub(super) type KillReply = oneshot::Sender<io::Result<()>>;

pub(super) struct Supervisor {
    child: Box<dyn Child>,
    tree: Option<ProcessTree>,
    is_exit: bool,
}

impl Supervisor {
    pub(super) fn new(child: Box<dyn Child>, tree: Option<ProcessTree>) -> Self {
        Self {
            child,
            tree,
            is_exit: false,
        }
    }

    pub(super) async fn supervise(
        mut self,
        mut kill_requests: mpsc::UnboundedReceiver<KillReply>,
        state: Arc<ProcessState>,
        start: Instant,
    ) {
        let mut is_kill = false;
        let outcome = loop {
            let request = tokio::select! {
                biased;
                outcome = self.child.wait() => break outcome,
                request = kill_requests.recv() => request,
            };

            is_kill = true;

            let Some(reply) = request else {
                let _ = self.kill();

                break self.child.wait().await;
            };
            let _ = reply.send(self.kill());
        };

        self.is_exit = true;
        state.set_exit(outcome.map(|exit_status| Exit {
            status: exit_status,
            is_kill,
            run_time: start.elapsed(),
        }));
    }

    fn kill(&mut self) -> io::Result<()> {
        if let Some(tree) = &self.tree {
            tree.kill()?;
        }

        self.child.start_kill()
    }
}

/// Dropping the `LocalSet` before process exit kills the process tree; `kill_on_drop` terminates the child process.
impl Drop for Supervisor {
    fn drop(&mut self) {
        if !self.is_exit
            && let Some(tree) = &self.tree
        {
            let _ = tree.kill();
        }
    }
}
