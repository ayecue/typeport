use std::io;
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{mpsc, oneshot};

use super::{Child, Exit, ProcessState, ProcessTree};

pub(super) type KillReply = oneshot::Sender<io::Result<()>>;

pub(in crate::process::host) struct Supervisor {
    child: Box<dyn Child>,
    tree: Option<ProcessTree>,
    is_exit: bool,
}

impl Supervisor {
    pub(in crate::process::host) fn new(child: Box<dyn Child>, tree: Option<ProcessTree>) -> Self {
        Self {
            child,
            tree,
            is_exit: false,
        }
    }

    pub(in crate::process::host) fn id(&self) -> Option<u32> {
        self.child.id()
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

            let result = self.kill();

            is_kill |= result.is_ok();

            let Some(reply) = request else {
                break self.child.wait().await;
            };
            let _ = reply.send(result);
        };

        self.is_exit = outcome.is_ok();
        state.set_exit(outcome.map(|exit_status| Exit {
            status: exit_status,
            is_kill,
            run_time: start.elapsed(),
        }));
    }

    fn kill(&mut self) -> io::Result<()> {
        let tree = self.tree.as_ref().map(ProcessTree::kill).transpose();

        tree.and(self.child.start_kill())
    }
}

// A prepared or adopted child need not have Tokio's kill_on_drop option.
impl Drop for Supervisor {
    fn drop(&mut self) {
        if !self.is_exit {
            let _ = self.kill();
        }
    }
}
