use std::task::{Context, Poll};

use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::Driver;
use duplex_transport::frame::Rejection;

use crate::channel::endpoint::ChannelEndpoint;
use crate::exchange::{Event, ExchangeInput};
use crate::keys::EntryId;

impl<P: Peer, D: Driver> ExchangeInput for ChannelEndpoint<P, D> {
    fn poll_outcome(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event> {
        self.store.handles().poll_outcome(id, context)
    }

    fn poll_event(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event> {
        let Poll::Ready((event, credit)) = self.store.streams().poll_input_event(id, context)
        else {
            return Poll::Pending;
        };

        if let Some(count) = credit {
            self.exchange().write_credit(id, count);
        }

        Poll::Ready(event)
    }

    fn fail_input(&self, id: EntryId, rejection: Rejection) {
        match self.store.handles().is_outbound(id) {
            Some(true) => self.cancel_outbound(id, ErrorCode::Cancellation),
            Some(false) => self.reject_inbound(id, rejection),
            _ => {}
        }
    }
}
