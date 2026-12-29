use duplex_core::ErrorCode;
use duplex_transport::{DriverCapabilities, PreparedTransport, StartError, Transport};

use super::OwnedPort;
use crate::{PostMessageDriver, TransportSetup, WorkerFamily};

/// Ends its transport when dropped, even if the application retains a clone.
pub(in crate::web) struct TransportOwner<R: DriverCapabilities<TransportKind = WorkerFamily>> {
    transport: Transport<PostMessageDriver<R>>,
    prepared: Option<PreparedTransport<PostMessageDriver<R>>>,
    // Dropped last: the transport posts its final messages to the port.
    _port: OwnedPort,
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> TransportOwner<R> {
    pub(in crate::web) fn prepare(
        mut port: OwnedPort,
        attachment: R,
        setup: TransportSetup,
    ) -> Self {
        let prepared = setup.prepare(PostMessageDriver::new(port.bind(), attachment));

        Self {
            transport: prepared.transport().clone(),
            prepared: Some(prepared),
            _port: port,
        }
    }

    pub(in crate::web) fn transport(&self) -> &Transport<PostMessageDriver<R>> {
        &self.transport
    }

    pub(in crate::web) fn start(&mut self) -> Result<(), StartError> {
        if let Some(prepared) = self.prepared.take() {
            prepared.start()?;
        }

        Ok(())
    }
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> Drop for TransportOwner<R> {
    fn drop(&mut self) {
        // An unstarted owner revokes its registrations without output.
        self.prepared.take();
        if self.transport.end_reason().is_none() {
            self.transport.close_all(ErrorCode::ClosedChannel);
            self.transport
                .downgrade()
                .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
        }
    }
}
