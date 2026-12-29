use std::rc::Rc;

use duplex_core::{Capabilities, Peer, Protocol, Role, Side};
use duplex_local_messaging::Port;
use duplex_local_messaging::relay::RelayPort;
use duplex_transport::endpoint::RegistrationError;
use duplex_transport::{CompletionMode, Driver, Transport};

use super::Relay;
use crate::RelayError;
use crate::endpoint::RelayEndpoint;
use crate::link::RelayLink;

impl<D: Driver> Relay<D> {
    pub fn spawn<P: Peer>(transport: &Transport<D>, spawn: impl FnOnce(Port)) -> Self {
        Self::try_spawn::<P>(transport, spawn).expect("cannot register relay")
    }

    pub fn try_spawn<P: Peer>(
        transport: &Transport<D>,
        spawn: impl FnOnce(Port),
    ) -> Result<Self, RelayError> {
        Self::register(
            transport,
            P::Protocol::CHANNEL_ID,
            P::Side::ROLE,
            P::Protocol::REQUIRES,
            P::Protocol::SECURITY,
            P::Protocol::SIGNED,
            spawn,
        )
    }

    pub fn spawn_channel(
        transport: &Transport<D>,
        channel: u32,
        role: Role,
        spawn: impl FnOnce(Port),
    ) -> Self {
        Self::try_spawn_channel(transport, channel, role, spawn).expect("cannot register relay")
    }

    pub fn try_spawn_channel(
        transport: &Transport<D>,
        channel: u32,
        role: Role,
        spawn: impl FnOnce(Port),
    ) -> Result<Self, RelayError> {
        Self::register(
            transport,
            channel,
            role,
            Capabilities::NONE,
            duplex_core::SecurityLevel::None,
            false,
            spawn,
        )
    }

    fn register(
        transport: &Transport<D>,
        channel: u32,
        role: Role,
        requires: Capabilities,
        security: duplex_core::SecurityLevel,
        signed: bool,
        spawn: impl FnOnce(Port),
    ) -> Result<Self, RelayError> {
        if let Some(reason) = transport.end_reason() {
            return Err(RelayError::Disconnected(reason));
        }

        if D::COMPLETION == CompletionMode::Untracked {
            return Err(RelayError::UntrackedDriver);
        }

        if !D::CAPABILITIES.supports(role, Capabilities::NONE) {
            return Err(RelayError::UnsupportedRole);
        }

        if !D::CAPABILITIES.contains(requires) {
            return Err(RelayError::MissingCapabilities);
        }

        if !transport.matches_security(security, signed) {
            return Err(RelayError::Insecure);
        }

        let (
            RelayPort {
                sender: port_sender,
                receiver,
            },
            task_port,
        ) = RelayPort::create_pair();
        let port_output = port_sender.status();
        let (_, endpoint) = transport
            .attach_endpoint(channel, role, |access| {
                RelayEndpoint::new(
                    port_sender,
                    receiver.control(),
                    RelayLink::new(access, channel, role),
                )
            })
            .map_err(|error| match error {
                RegistrationError::Duplicate => RelayError::DuplicateEndpoint,
                RegistrationError::UnsupportedRole => RelayError::UnsupportedRole,
                RegistrationError::TransportEnd(reason) => RelayError::Disconnected(reason),
            })?;

        // The relay detaches its endpoint when `spawn` panics.
        let relay = Self {
            link: Rc::clone(&endpoint.link),
            receiver,
            port_output,
        };

        spawn(task_port);

        Ok(relay)
    }
}
