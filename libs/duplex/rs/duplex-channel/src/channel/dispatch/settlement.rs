use duplex_core::Peer;
use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::channel::output::RequestCancellation;
use crate::exchange::Event;
use crate::keys::EntryId;
use crate::keys::work::Work;

pub(in crate::channel) struct SettlementDispatch<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
}

impl<'a, P: Peer, D: Driver> SettlementDispatch<'a, P, D> {
    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self { exchange }
    }

    pub(in crate::channel) fn release_on_settle(
        &self,
        transport: &EndpointTransport<D>,
        id: EntryId,
        event: Event,
        stream_error: &Error,
    ) {
        self.exchange
            .output
            .invalidate_write(self.exchange.transport, id);
        self.exchange.output.discard_deferred_credit(
            self.exchange.store,
            id,
            FrameKind::ResponseCredit,
        );

        if !transport.has_queued_work() {
            self.exchange
                .store
                .handles()
                .settle_immediate(id, event, stream_error);

            return;
        }

        if self
            .exchange
            .store
            .handles()
            .queue_settlement(id, event, stream_error)
        {
            transport.enqueue(Work::Settlement(id).into_token());
        }
    }

    pub(in crate::channel) fn handle_settle(&self, id: EntryId) {
        if let Some(has_error) = self.exchange.store.handles().deliver_response_item(id) {
            if has_error {
                RequestCancellation::new(self.exchange)
                    .cancel_outbound(id, ErrorCode::Cancellation);
            }

            return;
        }

        self.exchange
            .output
            .invalidate_write(self.exchange.transport, id);
        self.exchange.store.handles().settle_response(id);
    }
}
