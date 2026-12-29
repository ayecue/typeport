use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::Driver;

use crate::channel::endpoint::ChannelEndpoint;
use crate::exchange::ExchangeLifetime;
use crate::keys::EntryId;

impl<P: Peer, D: Driver> ExchangeLifetime for ChannelEndpoint<P, D> {
    fn release(&self, id: EntryId) {
        self.store.handles().release(id);
    }

    fn release_input(&self, id: EntryId) {
        self.store.handles().release_input(id);
    }

    fn release_output(&self, id: EntryId) {
        self.store.handles().release_output(id);
    }

    fn cancel_message(&self, id: EntryId) {
        self.cancel_outbound(id, ErrorCode::Cancellation);
    }

    fn is_complete(&self, id: EntryId) -> bool {
        !self.store.handles().is_active(id)
    }
}
