use std::fmt::Debug;
use std::io;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use duplex_core::ErrorCode;
use duplex_transport::{Driver, Error, Transport};

use super::lifecycle::{Lifecycle, ProcessState};
use super::streams::Stdin;
use super::{Exit, ProcessError};
use crate::process::connection::Connection;

pub struct Process<D: Driver> {
    pub(super) connection: Connection<D>,
    pub(super) stdin: Rc<Stdin>,
    pub(super) lifecycle: Lifecycle,
}

impl<D: Driver> Process<D> {
    pub const STOP_GRACE: Duration = Duration::from_secs(5);

    pub(super) fn state(&self) -> &Arc<ProcessState> {
        self.lifecycle.state()
    }

    pub fn transport(&self) -> &Transport<D> {
        &self.connection.0
    }

    /// `None` for an in-process worker or after the process is reaped.
    pub fn id(&self) -> Option<u32> {
        self.lifecycle.id()
    }

    /// Starts at a UTF-8 character boundary.
    pub fn stderr_tail(&self) -> String {
        self.lifecycle.stderr_tail()
    }

    /// `None` while the worker runs.
    pub fn exit(&self) -> Option<io::Result<Exit>> {
        self.lifecycle.exit()
    }

    pub async fn wait(&self) -> io::Result<Exit> {
        self.lifecycle.wait().await
    }

    /// Returns after the worker and every process sharing its standard error exit, or immediately when standard error
    /// is not captured.
    pub async fn wait_stderr(&self) {
        self.lifecycle.wait_stderr().await;
    }

    /// For a disconnected channel, waits up to `exit_wait` for the worker exit and up to `exit_wait` again for
    /// standard error.
    pub async fn explain<F: Debug>(&self, error: Error<F>) -> ProcessError<F> {
        let Error::ChannelEnd(code) = &error else {
            return ProcessError::Call(error);
        };
        let code = *code;
        let exit_wait = self.lifecycle.exit_wait();

        match tokio::time::timeout(exit_wait, self.wait()).await {
            Ok(Ok(exit)) => {
                let _ = tokio::time::timeout(exit_wait, self.wait_stderr()).await;

                ProcessError::Exit {
                    error,
                    exit,
                    stderr_tail: self.stderr_tail(),
                }
            }
            Ok(Err(wait)) => ProcessError::Wait { error, wait },
            Err(_) if code == ErrorCode::Timeout => ProcessError::Unhealthy(error),
            Err(_) => ProcessError::Call(error),
        }
    }

    pub async fn stop(&self, grace: Duration) -> io::Result<Exit> {
        if let Some(exit) = self.exit() {
            return exit;
        }

        let shutdown = async {
            self.transport().close_all(ErrorCode::ClosedChannel);

            // A disconnected transport still needs to release the child's input.
            let _ = self.transport().drain().await;

            self.stdin.close().await;

            self.wait().await
        };

        if let Ok(exit) = tokio::time::timeout(grace, shutdown).await {
            return exit;
        }

        self.kill().await
    }

    pub async fn kill(&self) -> io::Result<Exit> {
        self.lifecycle.kill().await
    }
}
