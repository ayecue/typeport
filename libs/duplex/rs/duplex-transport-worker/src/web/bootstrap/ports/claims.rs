use duplex_transport::{DriverCapabilities, Transport};

use super::StartableTransport;
use crate::web::bootstrap::error::{ClaimError, InvalidBootstrap};
use crate::web::bootstrap::scope::PanicRegistry;
use crate::web::message_port::{OwnedPort, TransportOwner};
use crate::{PostMessageDriver, TransportSetup, WorkerFamily};

/// The ports of one bootstrap. Claim each with the roles that this worker plays on it.
pub struct BootstrapPortTable {
    main: Option<OwnedPort>,
    channels: Vec<(u32, OwnedPort)>,
    owners: Vec<Box<dyn StartableTransport>>,
}

impl BootstrapPortTable {
    pub(super) fn new(
        main: OwnedPort,
        channels: &[u32],
        ports: Vec<OwnedPort>,
    ) -> Result<Self, InvalidBootstrap> {
        if ports.len() != channels.len() {
            return Err(InvalidBootstrap::PortCount {
                channels: channels.len(),
                ports: ports.len(),
            });
        }

        for (index, channel) in channels.iter().enumerate() {
            if channels[..index].contains(channel) {
                return Err(InvalidBootstrap::DuplicateChannel(*channel));
            }
        }

        Ok(Self {
            main: Some(main),
            channels: channels.iter().copied().zip(ports).collect(),
            owners: Vec::new(),
        })
    }

    /// Without its own port, a channel belongs on the main port.
    #[must_use]
    pub fn has_channel(&self, channel: u32) -> bool {
        self.channels.iter().any(|(id, _)| *id == channel)
    }

    pub fn claim_main<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        &mut self,
        attachment: R,
        setup: impl Into<TransportSetup>,
    ) -> Result<Transport<PostMessageDriver<R>>, ClaimError> {
        let port = self.main.take().ok_or(ClaimError::MainPortClaimed)?;

        Ok(self.prepare(port, attachment, setup.into()))
    }

    pub fn claim_channel<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        &mut self,
        channel: u32,
        attachment: R,
        setup: impl Into<TransportSetup>,
    ) -> Result<Transport<PostMessageDriver<R>>, ClaimError> {
        let index = self
            .channels
            .iter()
            .position(|(id, _)| *id == channel)
            .ok_or(ClaimError::MissingChannel(channel))?;
        let (_, port) = self.channels.remove(index);

        Ok(self.prepare(port, attachment, setup.into()))
    }

    fn prepare<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        &mut self,
        port: OwnedPort,
        attachment: R,
        setup: TransportSetup,
    ) -> Transport<PostMessageDriver<R>> {
        let owner = TransportOwner::prepare(port, attachment, setup);
        let transport = owner.transport().clone();

        PanicRegistry::register(transport.downgrade());
        self.owners.push(Box::new(owner));

        transport
    }

    pub(in crate::web::bootstrap) fn has_main(&self) -> bool {
        self.main.is_some()
    }

    pub(in crate::web::bootstrap) fn first_channel(&self) -> Option<u32> {
        self.channels.first().map(|(channel, _)| *channel)
    }

    pub(in crate::web::bootstrap) fn into_owners(self) -> Vec<Box<dyn StartableTransport>> {
        self.owners
    }
}
