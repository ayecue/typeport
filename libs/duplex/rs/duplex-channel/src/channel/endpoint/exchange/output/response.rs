use std::task::{Context, Poll};

use duplex_core::Peer;
use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::frame::{MessageSegment, Rejection};
use duplex_transport::{Driver, Error};

use crate::channel::endpoint::ChannelEndpoint;
use crate::channel::output::FlushOutcome;
use crate::codec::Payload;
use crate::exchange::{ExchangeLifetime, ResponseOutput};
use crate::keys::EntryId;

impl<P: Peer, D: Driver> ResponseOutput for ChannelEndpoint<P, D> {
    fn poll_response_capacity(
        &self,
        id: EntryId,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>> {
        if self.is_complete(id) {
            return Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ClosedChannel)));
        }

        self.output
            .discard_deferred_credit(&self.store, id, FrameKind::MessageCredit);

        self.output
            .poll_write_capacity(&self.exchange(), id, context)
    }

    fn prepare_response_write(&self, id: EntryId) -> bool {
        self.output
            .discard_deferred_credit(&self.store, id, FrameKind::MessageCredit);

        self.transport.upgrade().is_some_and(|transport| {
            self.output
                .flush_deferred_frames(&self.exchange(), self.lifecycle.current_generation())
                == FlushOutcome::Complete
                && transport.has_capacity()
        })
    }

    fn defer_response(&self, id: EntryId, write: Box<dyn FnOnce()>) {
        if let Some(transport) = self.transport.upgrade() {
            self.output.capacity().insert_deferred_response(id, write);
            self.output.request_capacity(&transport);
        }
    }

    fn respond(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        let on_overload = |code| self.close(code);

        let outcome = self
            .response_sender(&on_overload)
            .write_response(id, segment, value);

        if let Err(error) = &outcome {
            self.record_error(error);
        }

        outcome
    }

    fn finish_response(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        let on_overload = |code| self.close(code);

        let outcome = self
            .response_sender(&on_overload)
            .write_response_and_release(id, segment, value, true);

        if let Err(error) = &outcome {
            self.record_error(error);
        }

        outcome
    }

    fn reject(&self, id: EntryId, rejection: Rejection) {
        self.reject_inbound(id, rejection);
        self.store.handles().release(id);
    }
}
