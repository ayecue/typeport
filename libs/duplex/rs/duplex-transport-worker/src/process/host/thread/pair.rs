use std::io;

use duplex_transport::{DriverCapabilities, TransportOptions};
use duplex_transport_stream::{StreamDriver, StreamFamily};
use tokio::io::DuplexStream;
use tokio::sync::oneshot;

use super::super::{PreparedProcess, StderrMode};
use super::child::InProcessChild;

impl<R: DriverCapabilities<TransportKind = StreamFamily>> PreparedProcess<StreamDriver<R>> {
    const IN_PROCESS_BUFFER: usize = 1 << 16;

    /// The child owns the other ends immediately, as with a spawned process. It must
    /// terminate on EOF because the host cannot forcibly stop another thread.
    pub fn spawn_thread(
        roles: R,
        name: &str,
        serve: impl FnOnce(DuplexStream, DuplexStream) + Send + 'static,
        options: TransportOptions,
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

        Ok(Self::adopt(
            roles,
            InProcessChild::new(end),
            host_reader,
            host_writer,
            None,
            StderrMode::Null,
            options,
        ))
    }
}
