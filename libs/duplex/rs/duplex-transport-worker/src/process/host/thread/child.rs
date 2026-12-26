use std::io;

use tokio::sync::oneshot;

use super::super::{Child, ExitFuture};

pub(super) struct InProcessChild {
    end: Option<oneshot::Receiver<()>>,
}

impl InProcessChild {
    pub(super) fn new(end: oneshot::Receiver<()>) -> Self {
        Self { end: Some(end) }
    }
}

impl Child for InProcessChild {
    fn id(&self) -> Option<u32> {
        None
    }

    fn wait(&mut self) -> ExitFuture<'_> {
        Box::pin(async move {
            if let Some(end) = &mut self.end {
                let _ = end.await;

                self.end = None;
            }

            Ok(None)
        })
    }

    fn start_kill(&mut self) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "a worker on a thread of this process can't be killed",
        ))
    }
}
