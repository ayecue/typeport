use std::cell::{Cell, RefCell};

use duplex_core::{ConnectionId, ErrorCode, Role};
use duplex_strategy::Bundle;
use duplex_transport::endpoint::{EndpointTransport, RemoteAliasTable, WritePermit};
use duplex_transport::{Driver, Error};

use super::RelayClose;

pub(crate) struct RelayForwarder {
    pub(super) channel: u32,
    pub(super) local_role: Role,
    bundle: Cell<Bundle>,
    batch: RefCell<Option<Vec<u8>>>,
    aliases: RefCell<RemoteAliasTable>,
}

impl RelayForwarder {
    pub(crate) fn new(channel: u32, local_role: Role) -> Self {
        Self {
            channel,
            local_role,
            bundle: Cell::new(Bundle::Common),
            batch: RefCell::default(),
            aliases: RefCell::default(),
        }
    }

    pub(crate) fn pending_bytes(&self) -> usize {
        self.batch.borrow().as_ref().map_or(0, Vec::len)
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.batch.borrow().is_some()
    }

    pub(crate) fn store_batch(&self, batch: Vec<u8>) {
        self.batch.replace(Some(batch));
    }

    pub(crate) fn take_batch(&self) -> Option<Vec<u8>> {
        self.batch.take()
    }

    pub(crate) fn forward_batch<D: Driver>(
        &self,
        transport: &EndpointTransport<D>,
        close: &RelayClose,
        batch: &[u8],
    ) -> Result<bool, Error> {
        transport.try_forward(
            batch,
            self.bundle.get(),
            &self.aliases,
            |connection, range| {
                Self::track_connection(close, connection, batch, range);
            },
        )
    }

    pub(crate) fn close_remote<D: Driver>(
        &self,
        permit: WritePermit<'_, D>,
        connection: ConnectionId,
        reason: ErrorCode,
    ) {
        let _ = permit.forward_close(connection, reason, self.bundle.get());
    }
}
