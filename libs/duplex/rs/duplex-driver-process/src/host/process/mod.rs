mod child;
mod command;
mod error;
mod exit;
mod lifecycle;
mod plain;
mod state;
mod stdin;
mod supervisor;
mod thread;
mod tree;

use std::fmt::Debug;
use std::io;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use child::InProcessChild;
pub use child::{Child, ExitFuture};
pub use command::Command;
use duplex_core::{Error, ErrorCode, Transport};
use duplex_driver_stream::StreamDriver;
pub use error::ProcessError;
pub use exit::Exit;
use lifecycle::Lifecycle;
pub use plain::PlainProcess;
pub(crate) use state::ProcessState;
use stdin::Stdin;
pub use thread::ProcessThread;
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::sync::oneshot;
use tree::ProcessTree;

use crate::host::stderr::StderrMode;

/// A worker using duplex over standard input and output. Dropping kills the worker and, with `Command::kill_tree`,
/// its process tree.
pub struct Process {
    transport: Transport<StreamDriver>,
    stdin: Rc<Stdin>,
    lifecycle: Lifecycle,
}

impl Process {
    /// Default for `Command::exit_wait`.
    pub const EXIT_WAIT: Duration = Duration::from_secs(2);
    const IN_PROCESS_BUFFER: usize = 1 << 16;
    /// Default grace period for `stop`.
    pub const STOP_GRACE: Duration = Duration::from_secs(5);

    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn from_parts(
        child: impl Child,
        stdout: impl AsyncRead + Unpin + 'static,
        stdin: impl AsyncWrite + Unpin + 'static,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
    ) -> Self {
        Self::start(
            Box::new(child),
            stdout,
            stdin,
            stderr,
            stderr_mode,
            None,
            Self::EXIT_WAIT,
        )
    }

    /// `serve` receives the worker streams, typically through `Worker::serve_stream`. The worker has no exit status,
    /// standard error, or kill support.
    ///
    /// # Panics
    ///
    /// Outside a `LocalSet`.
    pub fn in_process(
        name: &str,
        serve: impl FnOnce(DuplexStream, DuplexStream) + Send + 'static,
    ) -> io::Result<Self> {
        let (host_reader, worker_writer) = tokio::io::duplex(Self::IN_PROCESS_BUFFER);
        let (worker_reader, host_writer) = tokio::io::duplex(Self::IN_PROCESS_BUFFER);
        let (end_sender, end) = oneshot::channel();

        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                serve(worker_reader, worker_writer);

                let _ = end_sender.send(());
            })?;

        Ok(Self::start(
            Box::new(InProcessChild::new(end)),
            host_reader,
            host_writer,
            None,
            StderrMode::Null,
            None,
            Self::EXIT_WAIT,
        ))
    }

    pub(super) fn start(
        child: Box<dyn Child>,
        stdout: impl AsyncRead + Unpin + 'static,
        stdin: impl AsyncWrite + Unpin + 'static,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        tree: Option<ProcessTree>,
        exit_wait: Duration,
    ) -> Self {
        let (stdin, stdin_writer) = Stdin::create(stdin);
        let lifecycle = Lifecycle::start(child, stderr, stderr_mode, tree, exit_wait);

        Self {
            transport: StreamDriver::create_named_transport(crate::TRANSPORT, stdout, stdin_writer),
            stdin,
            lifecycle,
        }
    }

    pub(super) fn state(&self) -> &Arc<ProcessState> {
        self.lifecycle.state()
    }

    pub fn transport(&self) -> &Transport<StreamDriver> {
        &self.transport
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

        self.transport.close_all(ErrorCode::ClosedChannel);
        self.stdin.request_close().await;

        if let Ok(exit) = tokio::time::timeout(grace, self.wait()).await {
            return exit;
        }

        self.kill().await
    }

    pub async fn kill(&self) -> io::Result<Exit> {
        self.lifecycle.kill().await
    }
}
