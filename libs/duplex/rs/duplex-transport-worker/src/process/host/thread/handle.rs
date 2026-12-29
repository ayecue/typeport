use std::io;
use std::sync::Arc;
use std::time::Duration;

use duplex_tokio::{CallError, LocalCaller, LocalThread};
use duplex_transport::Driver;

use crate::process::host::lifecycle::ProcessState;
use crate::process::host::{Exit, PreparedProcess, Process};

/// Dropping stops the worker with `Process::STOP_GRACE` and terminates its thread. On a Tokio runtime thread,
/// where a graceful stop would block, dropping kills the worker instead.
pub struct ProcessThread<D: Driver, S: 'static> {
    thread: Option<LocalThread<(Process<D>, S)>>,
    caller: LocalCaller<(Process<D>, S)>,
    process_state: Arc<ProcessState>,
}

impl<D: Driver, S: 'static> ProcessThread<D, S> {
    /// `setup` runs on the new thread's current-thread runtime and `LocalSet`; its error is returned.
    pub fn start(
        name: &str,
        setup: impl FnOnce() -> io::Result<(PreparedProcess<D>, S)> + Send + 'static,
    ) -> io::Result<Self> {
        let (state_sender, state_receiver) = std::sync::mpsc::sync_channel(1);
        let thread = LocalThread::start(name, move || {
            let (owner, state) = setup()?;
            let process = owner.start().map_err(io::Error::other)?;
            let _ = state_sender.send(Arc::clone(process.state()));

            Ok((process, state))
        })?;
        let process_state = state_receiver
            .recv()
            .map_err(|_| io::Error::other("the worker's thread ended before its start"))?;

        Ok(Self {
            caller: thread.caller(),
            thread: Some(thread),
            process_state,
        })
    }

    pub fn caller(&self) -> LocalCaller<(Process<D>, S)> {
        self.caller.clone()
    }

    pub fn stderr_tail(&self) -> String {
        self.process_state.stderr_tail()
    }

    /// `None` while the worker runs.
    pub fn exit(&self) -> Option<io::Result<Exit>> {
        self.process_state.exit()
    }

    pub fn stop(&self, grace: Duration) -> io::Result<Exit> {
        self.caller
            .call_sync(move |state| async move { state.0.stop(grace).await })
            .map_err(Self::describe_call_error)?
    }

    fn describe_call_error(error: CallError) -> io::Error {
        match error {
            CallError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, error.to_string()),
            CallError::ThreadEnd => io::Error::other(error.to_string()),
        }
    }
}

impl<D: Driver, S: 'static> Drop for ProcessThread<D, S> {
    fn drop(&mut self) {
        if self.process_state.exit().is_none() {
            let _ = self.stop(Process::<D>::STOP_GRACE);
        }

        self.thread.take();
    }
}
