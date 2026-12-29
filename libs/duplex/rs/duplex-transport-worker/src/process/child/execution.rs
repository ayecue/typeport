use std::fmt::Display;
use std::future::Future;
use std::io;
use std::process::ExitCode;

use duplex_transport::{DriverCapabilities, PreparedTransport, Transport};
use duplex_transport_stream::{StreamDriver, StreamFamily};
use tokio::runtime::Builder;
use tokio::task::LocalSet;

use super::Worker;
use crate::process::connection::Connection;

impl Worker {
    pub(super) fn run<R, F, Fut, E>(
        self,
        prepare: impl FnOnce(
            duplex_transport::TransportOptions,
        ) -> io::Result<PreparedTransport<StreamDriver<R>>>,
        setup: F,
    ) -> ExitCode
    where
        R: DriverCapabilities<TransportKind = StreamFamily>,
        F: FnOnce(&Transport<StreamDriver<R>>) -> Result<Fut, E>,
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
            let result = async {
                let owner = prepare(self.transport_options)?;
                let serve = setup(owner.transport())
                    .map_err(|error| io::Error::other(error.to_string()))?;
                let connection = Connection(owner.start().map_err(io::Error::other)?);

                tokio::select! {
                    biased;
                    outcome = serve => outcome.map_err(|error| io::Error::other(error.to_string())),
                    () = connection.0.driver().await_disconnect() => Ok(()),
                }
            }
            .await;

            if let Err(error) = result {
                eprintln!("error: {error}");

                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        });

        runtime.shutdown_background();

        exit_code
    }
}
