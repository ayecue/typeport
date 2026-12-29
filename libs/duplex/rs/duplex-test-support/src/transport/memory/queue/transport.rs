use duplex_core::Role;
use duplex_transport::Transport;

use super::state::AttachedPeer;
use super::{Memory, MemoryQueue};

impl Memory {
    #[must_use]
    pub fn create_transports() -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        Self::create_transports_with_options(
            duplex_transport::TransportOptions::default(),
            duplex_transport::TransportOptions::default(),
        )
    }

    pub fn create_transports_with_options(
        client_options: duplex_transport::TransportOptions,
        provider_options: duplex_transport::TransportOptions,
    ) -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        let queue = MemoryQueue::default();
        let client = queue.create_transport_with_options(0, Role::Client, client_options);
        let provider = queue.create_transport_with_options(1, Role::Provider, provider_options);

        (client, provider, queue)
    }

    #[cfg(feature = "security")]
    #[must_use]
    pub fn create_secure_transports(
        client: duplex_transport::Security,
        provider: duplex_transport::Security,
    ) -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        let queue = MemoryQueue::default();

        queue.0.is_sealed.set(true);

        let provider = queue.create_secure_transport(1, Role::Provider, provider);
        let client = queue.create_secure_transport(0, Role::Client, client);

        (client, provider, queue)
    }
}

impl MemoryQueue {
    pub(in crate::transport::memory) fn create_transport(
        &self,
        index: usize,
        role: Role,
    ) -> Transport<Memory> {
        self.create_transport_with_options(
            index,
            role,
            duplex_transport::TransportOptions::default(),
        )
    }

    pub(in crate::transport::memory) fn create_transport_with_options(
        &self,
        index: usize,
        role: Role,
        options: duplex_transport::TransportOptions,
    ) -> Transport<Memory> {
        let transport = Transport::prepare(
            Memory {
                queue: self.clone(),
                remote_index: 1 - index,
                sequence: std::cell::Cell::default(),
            },
            options,
        )
        .start()
        .unwrap();

        self.0.peers.borrow_mut()[index] = Some(AttachedPeer {
            role,
            transport: transport.downgrade(),
        });

        transport
    }

    #[cfg(feature = "security")]
    fn create_secure_transport(
        &self,
        index: usize,
        role: Role,
        security: duplex_transport::Security,
    ) -> Transport<Memory> {
        let transport = Transport::prepare_with_security(
            Memory {
                queue: self.clone(),
                remote_index: 1 - index,
                sequence: std::cell::Cell::default(),
            },
            security,
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();

        self.0.peers.borrow_mut()[index] = Some(AttachedPeer {
            role,
            transport: transport.downgrade(),
        });

        transport
    }
}
