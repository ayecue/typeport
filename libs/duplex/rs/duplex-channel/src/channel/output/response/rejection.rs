use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_core::{ConnectionId, Peer};
use duplex_transport::Driver;
use duplex_transport::frame::Rejection;

use crate::channel::context::ExchangeContext;
use crate::channel::output::DeferrableFrame;
use crate::keys::EntryId;

pub(in crate::channel) struct RejectionSender<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
    close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> RejectionSender<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            close_on_overload,
        }
    }

    pub(in crate::channel) fn reject_inbound(&self, id: EntryId, rejection: impl Into<Rejection>) {
        let rejection = rejection.into();
        let error = rejection.error();
        let Some((connection, exchange_id)) =
            self.exchange.store.handles().begin_inbound_rejection(id)
        else {
            return;
        };
        let generation = self.exchange.lifecycle.current_generation();

        self.exchange.output.discard_deferred_credit(
            self.exchange.store,
            id,
            FrameKind::MessageCredit,
        );

        let waker = self
            .exchange
            .output
            .withdraw_write(self.exchange.transport, id);

        if generation.is_some_and(|generation| self.exchange.is_live(generation)) {
            self.write_rejection(connection, exchange_id, rejection);
        }

        let response = self.exchange.output.capacity().remove_deferred_response(id);

        self.exchange
            .store
            .handles()
            .finish_inbound(id, &error, false);
        drop(response);
        if let Some(waker) = waker {
            waker.wake();
        }

        if let Some(transport) = self.exchange.transport.upgrade() {
            transport.resume_dispatch();
            transport.refresh_capacity();
        }
    }

    pub(in crate::channel) fn write_rejection(
        &self,
        connection: ConnectionId,
        exchange_id: u32,
        rejection: impl Into<Rejection>,
    ) {
        let within_limit = self.exchange.output.write_or_defer(
            &self.exchange,
            connection,
            DeferrableFrame::Rejection {
                exchange_id,
                rejection: rejection.into(),
            },
        );

        if !within_limit {
            (self.close_on_overload)(ErrorCode::Overload);
        }
    }
}
