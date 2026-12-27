use std::rc::Rc;
use std::time::Duration;

use duplex_transport::{
    Driver, DriverCapabilities, PreparedTransport, StartError, Transport, TransportOptions,
};
use duplex_transport_stream::{StreamDriver, StreamFamily};
use tokio::io::{AsyncRead, AsyncWrite};

use super::lifecycle::{Lifecycle, Supervisor};
use super::streams::Stdin;
use super::{Child, Command, Process, StderrMode};
use crate::process::TRANSPORT;
use crate::process::connection::Connection;

#[must_use]
pub struct PreparedProcess<D: Driver> {
    transport: PreparedTransport<D>,
    stdin: Rc<Stdin>,
    supervisor: Supervisor,
    stderr: Option<Box<dyn AsyncRead + Unpin>>,
    stderr_mode: StderrMode,
    exit_wait: Duration,
}

impl<R: DriverCapabilities<TransportKind = StreamFamily>> PreparedProcess<StreamDriver<R>> {
    pub fn adopt(
        roles: R,
        child: impl Child,
        stdout: impl AsyncRead + Unpin + 'static,
        stdin: impl AsyncWrite + Unpin + 'static,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        options: TransportOptions,
    ) -> Self {
        Self::prepare(
            roles,
            Supervisor::new(Box::new(child), None),
            stdout,
            stdin,
            stderr,
            stderr_mode,
            Command::EXIT_WAIT,
            options,
        )
    }

    #[expect(clippy::too_many_arguments)]
    pub(super) fn prepare(
        roles: R,
        supervisor: Supervisor,
        stdout: impl AsyncRead + Unpin + 'static,
        stdin: impl AsyncWrite + Unpin + 'static,
        stderr: Option<Box<dyn AsyncRead + Unpin>>,
        stderr_mode: StderrMode,
        exit_wait: Duration,
        options: TransportOptions,
    ) -> Self {
        let (stdin, writer) = Stdin::create(stdin);

        Self {
            transport: StreamDriver::prepare_with_name(roles, TRANSPORT, stdout, writer, options),
            stdin,
            supervisor,
            stderr,
            stderr_mode,
            exit_wait,
        }
    }
}

impl<D: Driver> PreparedProcess<D> {
    pub fn transport(&self) -> &Transport<D> {
        self.transport.transport()
    }

    pub fn id(&self) -> Option<u32> {
        self.supervisor.id()
    }

    /// Must run on the same local executor as registration.
    pub fn start(self) -> Result<Process<D>, StartError> {
        let connection = Connection(self.transport.start()?);

        Ok(Process {
            connection,
            stdin: self.stdin,
            lifecycle: Lifecycle::start(
                self.supervisor,
                self.stderr,
                self.stderr_mode,
                self.exit_wait,
            ),
        })
    }
}
