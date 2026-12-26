use std::rc::Weak;

use duplex_core::Peer;
use duplex_core::definition::ErrorCode;
use duplex_transport::Driver;
use duplex_transport::frame::Rejection;
use typedef_core::Validation;

use crate::channel::context::ExchangeContext;
use crate::channel::output::{RejectionSender, ResponseSender};
use crate::channel::router::{HandlerTable, RequestStart};
use crate::exchange::{ExchangeIo, IncomingExchange};
use crate::keys::EntryId;

pub(in crate::channel) struct RequestDispatch<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
    handlers: &'a HandlerTable<P>,
    exchange_channel: Weak<dyn ExchangeIo>,
    close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> RequestDispatch<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        handlers: &'a HandlerTable<P>,
        exchange_channel: Weak<dyn ExchangeIo>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            handlers,
            exchange_channel,
            close_on_overload,
        }
    }

    pub(in crate::channel) fn handle_message(&self, id: EntryId) {
        let Some(start) = self.exchange.store.begin_dispatch(
            id,
            self.exchange.settings.limits.active_responses,
            |type_id| self.handlers.find_message_dispatch(type_id),
        ) else {
            return;
        };
        let crate::exchange::store::DispatchStart {
            type_id,
            mut body,
            handler: dispatch,
            refs,
            reads,
        } = match start {
            Ok(start) => start,
            Err(code) => {
                self.rejection_sender().reject_inbound(id, code);

                return;
            }
        };
        let limit = ResponseSender::<P, D>::find_inbound_requirements(type_id).limit;

        if self.exchange.settings.validation.input
            && let Err(error) = body.validate(&Validation::Any, limit)
        {
            self.reject_request(id, Rejection::from_error(&error), refs);

            return;
        }

        dispatch(self, id, &body, reads);
    }

    fn rejection_sender(&self) -> RejectionSender<'_, P, D> {
        RejectionSender::new(self.exchange, self.close_on_overload)
    }
}

impl<P: Peer, D: Driver> RequestStart for RequestDispatch<'_, P, D> {
    fn start_request(&self, id: EntryId, reads: bool, refs: u8) -> Option<IncomingExchange> {
        if reads {
            self.exchange.start_input(id);
        }

        // Decoding or the initial credit write can cancel the request before a responder owns its references.
        let handles = self.exchange.store.handles();

        if !handles.is_active(id) {
            handles.release_by(id, refs);

            return None;
        }

        Some(IncomingExchange {
            channel: Weak::clone(&self.exchange_channel),
            message: id,
        })
    }

    fn reject_request(&self, id: EntryId, rejection: Rejection, refs: u8) {
        self.rejection_sender().reject_inbound(id, rejection);
        self.exchange.store.handles().release_by(id, refs);
    }
}
