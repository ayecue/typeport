use duplex_core::Peer;
use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::channel::output::DeferrableFrame;
use crate::exchange::CancelState;
use crate::keys::EntryId;

pub(in crate::channel) struct RequestCancellation<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
}

impl<'a, P: Peer, D: Driver> RequestCancellation<'a, P, D> {
    pub(in crate::channel) fn new(exchange: ExchangeContext<'a, P, D>) -> Self {
        Self { exchange }
    }

    pub(in crate::channel) fn cancel_outbound(&self, id: EntryId, code: ErrorCode) {
        // Earlier replies still precede the peer's queued Close in dispatch order.
        if self.exchange.controls.is_closing() {
            return;
        }

        let error = Error::Rejection(code);
        let handles = self.exchange.store.handles();
        let Some(state) = handles.outbound_cancel_state(id) else {
            return;
        };
        let lifecycle = self.exchange.lifecycle;
        let route = if state == CancelState::InFlight {
            lifecycle
                .current_connection()
                .zip(lifecycle.current_generation())
        } else {
            None
        };

        self.exchange
            .output
            .invalidate_write(self.exchange.transport, id);

        if route.is_some_and(|(_, generation)| !self.exchange.is_live(generation)) {
            return;
        }

        let Some(exchange_id) = handles.apply_outbound_cancel(id, &error, state, route.is_some())
        else {
            return;
        };

        if let Some((connection, generation)) = route {
            // Waking a credit waiter can settle this request or replace its session.
            if !self.exchange.is_live(generation)
                || self.exchange.store.find_response_target(exchange_id) != Some(id)
            {
                return;
            }

            self.exchange
                .output
                .exchange_frames()
                .discard_credit(FrameKind::ResponseCredit, exchange_id);

            let _ = self.exchange.output.write_or_defer(
                &self.exchange,
                connection,
                DeferrableFrame::Cancel { id, exchange_id },
            );
        } else if state == CancelState::BeforeDispatch
            && let Some(transport) = self.exchange.transport.upgrade()
        {
            transport.refresh_capacity();
        }
    }
}
