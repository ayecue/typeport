use std::fmt::Display;
use std::future::Future;
use std::io;
use std::process::ExitCode;

use duplex_transport::{DriverCapabilities, Transport};
use duplex_transport_stream::{StreamDriver, StreamFamily};
use tokio::io::{AsyncRead, AsyncWrite};

use super::PanicPolicy;
use crate::process::TRANSPORT;

#[derive(Debug, Clone)]
pub struct Worker {
    pub(super) panic_policy: PanicPolicy,
    pub(super) transport_options: duplex_transport::TransportOptions,
    is_stdout_for_transport: bool,
}

impl Worker {
    #[must_use]
    pub fn set_transport_options(mut self, options: duplex_transport::TransportOptions) -> Self {
        self.transport_options = options;

        self
    }

    pub fn new() -> Self {
        Self {
            panic_policy: PanicPolicy::default(),
            transport_options: duplex_transport::TransportOptions::default(),
            is_stdout_for_transport: true,
        }
    }

    #[must_use]
    pub fn set_panic_policy(mut self, panic_policy: PanicPolicy) -> Self {
        self.panic_policy = panic_policy;

        self
    }

    /// By default, program output is redirected to standard error; see `StreamDriver::prepare_reserved_stdio`.
    #[must_use]
    pub fn reserve_stdout(mut self, is_stdout_for_transport: bool) -> Self {
        self.is_stdout_for_transport = is_stdout_for_transport;

        self
    }

    /// Returns `SUCCESS` on transport disconnection and `FAILURE` after an error, which is written to standard error.
    /// Setup registers endpoints synchronously. Its returned future runs only after startup.
    pub fn serve<R, F, Fut, E>(self, roles: R, setup: F) -> ExitCode
    where
        R: DriverCapabilities<TransportKind = StreamFamily>,
        F: FnOnce(&Transport<StreamDriver<R>>) -> Result<Fut, E>,
        Fut: Future<Output = Result<(), E>>,
        E: Display,
    {
        let is_stdout_for_transport = self.is_stdout_for_transport;

        self.run(
            move |options| {
                if is_stdout_for_transport {
                    StreamDriver::prepare_reserved_stdio(roles, options).map_err(|error| {
                        io::Error::new(
                            error.kind(),
                            format!("standard output can't be reserved: {error}"),
                        )
                    })
                } else {
                    Ok(StreamDriver::prepare_stdio(roles, options))
                }
            },
            setup,
        )
    }

    /// The transport name remains `"stdio"`.
    pub fn serve_stream<R, F, Fut, E>(
        self,
        roles: R,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        setup: F,
    ) -> ExitCode
    where
        R: DriverCapabilities<TransportKind = StreamFamily>,
        F: FnOnce(&Transport<StreamDriver<R>>) -> Result<Fut, E>,
        Fut: Future<Output = Result<(), E>>,
        E: Display,
    {
        self.run(
            move |options| {
                Ok(StreamDriver::prepare_with_name(
                    roles, TRANSPORT, reader, writer, options,
                ))
            },
            setup,
        )
    }
}

impl Default for Worker {
    fn default() -> Self {
        Self::new()
    }
}
