mod handler;
mod panic;

use std::fmt::Display;
use std::future::Future;
use std::io;
use std::process::ExitCode;

use duplex_core::Transport;
use duplex_driver_stream::StreamDriver;
pub use handler::{HandlerError, HandlerThread, ResponseWriter};
pub use panic::PanicPolicy;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Builder;
use tokio::task::LocalSet;

#[derive(Debug, Clone, Copy)]
pub struct Worker {
    panic_policy: PanicPolicy,
    is_stdout_for_transport: bool,
}

impl Worker {
    pub fn new() -> Self {
        Self {
            panic_policy: PanicPolicy::default(),
            is_stdout_for_transport: true,
        }
    }

    #[must_use]
    pub fn panic_policy(mut self, panic_policy: PanicPolicy) -> Self {
        self.panic_policy = panic_policy;

        self
    }

    /// By default, program output is redirected to standard error; see `StreamDriver::from_reserved_stdio`.
    #[must_use]
    pub fn reserve_stdout(mut self, is_stdout_for_transport: bool) -> Self {
        self.is_stdout_for_transport = is_stdout_for_transport;

        self
    }

    /// Returns `SUCCESS` on transport disconnection and `FAILURE` after an error, which is written to standard error.
    /// `main` can return while a `HandlerThread` is blocked.
    pub fn serve<F, Fut, E>(self, serve: F) -> ExitCode
    where
        F: FnOnce(Transport<StreamDriver>) -> Fut,
        Fut: Future<Output = Result<(), E>>,
        E: Display,
    {
        let is_stdout_for_transport = self.is_stdout_for_transport;

        self.run(
            move || {
                if is_stdout_for_transport {
                    StreamDriver::from_reserved_stdio().map_err(|error| {
                        io::Error::new(
                            error.kind(),
                            format!("standard output can't be reserved: {error}"),
                        )
                    })
                } else {
                    Ok(StreamDriver::from_stdio())
                }
            },
            serve,
        )
    }

    /// The transport name remains `"stdio"`.
    pub fn serve_stream<F, Fut, E>(
        self,
        reader: impl AsyncRead + Unpin + 'static,
        writer: impl AsyncWrite + Unpin + 'static,
        serve: F,
    ) -> ExitCode
    where
        F: FnOnce(Transport<StreamDriver>) -> Fut,
        Fut: Future<Output = Result<(), E>>,
        E: Display,
    {
        self.run(
            move || {
                Ok(StreamDriver::create_named_transport(
                    crate::TRANSPORT,
                    reader,
                    writer,
                ))
            },
            serve,
        )
    }

    fn run<F, Fut, E>(
        self,
        transport: impl FnOnce() -> io::Result<Transport<StreamDriver>>,
        serve: F,
    ) -> ExitCode
    where
        F: FnOnce(Transport<StreamDriver>) -> Fut,
        Fut: Future<Output = Result<(), E>>,
        E: Display,
    {
        self.panic_policy.install();

        let runtime = match Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("error: the worker's runtime can't start: {error}");

                return ExitCode::FAILURE;
            }
        };
        let exit_code = LocalSet::new().block_on(&runtime, async move {
            let transport = match transport() {
                Ok(transport) => transport,
                Err(error) => {
                    eprintln!("error: {error}");

                    return ExitCode::FAILURE;
                }
            };
            let disconnect = transport.driver().disconnect_event();

            tokio::select! {
                biased;
                outcome = serve(transport) => match outcome {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        eprintln!("error: {error}");

                        ExitCode::FAILURE
                    }
                },
                () = disconnect => ExitCode::SUCCESS,
            }
        });

        runtime.shutdown_background();

        exit_code
    }
}

impl Default for Worker {
    fn default() -> Self {
        Self::new()
    }
}
