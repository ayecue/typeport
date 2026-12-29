use duplex_core::definition::{ErrorCode, FrameKind};
use duplex_core::{ConnectionId, Peer};
use duplex_transport::endpoint::EndpointTransport;
use duplex_transport::{Driver, Error};

use crate::channel::context::ExchangeContext;
use crate::channel::dispatch::SettlementDispatch;
use crate::channel::output::{RejectionSender, RequestCancellation};
use crate::exchange::Event;

pub(in crate::channel) struct FrameLimits<'a, P: Peer, D: Driver> {
    exchange: ExchangeContext<'a, P, D>,
    transport: &'a EndpointTransport<D>,
    close_on_overload: &'a dyn Fn(ErrorCode),
}

impl<'a, P: Peer, D: Driver> FrameLimits<'a, P, D> {
    pub(in crate::channel) fn new(
        exchange: ExchangeContext<'a, P, D>,
        transport: &'a EndpointTransport<D>,
        close_on_overload: &'a dyn Fn(ErrorCode),
    ) -> Self {
        Self {
            exchange,
            transport,
            close_on_overload,
        }
    }

    pub(in crate::channel) fn refuse_over_limit(
        &self,
        connection: Option<ConnectionId>,
        kind: Option<FrameKind>,
        id: Option<u32>,
    ) {
        let (Some(connection), Some(kind), Some(id)) = (connection, kind, id) else {
            return;
        };

        if !self.exchange.lifecycle.is_current(connection) {
            return;
        }

        let rejection_sender = RejectionSender::new(self.exchange, self.close_on_overload);

        match kind {
            FrameKind::Message => {
                if self.exchange.store.find_inbound_id(id).is_none() {
                    rejection_sender.write_rejection(connection, id, ErrorCode::Overload);
                }
            }
            FrameKind::MessageItem | FrameKind::MessageItems | FrameKind::MessageEnd => {
                if let Some(entry_id) = self.exchange.store.find_inbound_id(id) {
                    rejection_sender.reject_inbound(entry_id, ErrorCode::Overload);
                }
            }
            FrameKind::ResponseStart | FrameKind::ResponseItem | FrameKind::ResponseItems => {
                if let Some(entry_id) = self.exchange.store.find_response_target(id) {
                    RequestCancellation::new(self.exchange)
                        .cancel_outbound(entry_id, ErrorCode::Overload);
                }
            }
            FrameKind::ResponseEnd | FrameKind::Failure => {
                if let Some(entry) = self.exchange.store.find_response_target(id) {
                    let error = Error::Rejection(ErrorCode::Overload);

                    SettlementDispatch::new(self.exchange).release_on_settle(
                        self.transport,
                        entry,
                        Event::Error(error.clone()),
                        &error,
                    );
                }
            }
            _ => {}
        }
    }
}
