use duplex_core::Role;
use duplex_transport::Transport;

use super::state::AttachedPeer;
use super::{Memory, MemoryQueue};

impl Memory {
    #[must_use]
    pub fn create_transports() -> (Transport<Self>, Transport<Self>, MemoryQueue) {
        let queue = MemoryQueue::default();
        let client = queue.create_transport(0, Role::Client);
        let provider = queue.create_transport(1, Role::Provider);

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
        let transport = Transport::prepare(
            Memory {
                queue: self.clone(),
                remote_index: 1 - index,
                sequence: std::cell::Cell::default(),
            },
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
