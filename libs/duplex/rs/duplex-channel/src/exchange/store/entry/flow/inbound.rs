use std::time::Duration;

use duplex_core::ConnectionId;

use crate::codec::Body;
use crate::exchange::store::entry::Entry;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::InboundState;

impl Entry {
    pub(in crate::exchange::store) fn connection(&self) -> Option<ConnectionId> {
        match self.flow {
            Flow::Inbound(
                InboundState::Ready { connection, .. }
                | InboundState::HandlerActive { connection, .. },
            ) => Some(connection),
            _ => None,
        }
    }

    pub(in crate::exchange::store) fn is_ready(&self) -> bool {
        matches!(self.flow, Flow::Inbound(InboundState::Ready { .. }))
    }

    pub(in crate::exchange::store) fn is_ready_unary(&self) -> bool {
        self.is_ready() && self.streams.is_none()
    }

    pub(in crate::exchange::store) fn is_active(&self) -> bool {
        self.connection().is_some()
    }

    pub(in crate::exchange::store) fn begin_rejection(&mut self) -> Option<(ConnectionId, u32)> {
        let connection = self.connection()?;

        self.flow = Flow::Inbound(InboundState::Rejection);

        Some((connection, self.exchange_id))
    }

    pub(in crate::exchange::store) fn deadline(&self) -> Option<Duration> {
        match self.flow {
            Flow::Inbound(
                InboundState::Ready { deadline, .. } | InboundState::HandlerActive { deadline, .. },
            ) => deadline,
            _ => None,
        }
    }

    pub(in crate::exchange::store) fn set_deadline(&mut self, at: Duration) {
        if let Flow::Inbound(
            InboundState::Ready { deadline, .. } | InboundState::HandlerActive { deadline, .. },
        ) = &mut self.flow
        {
            *deadline = Some(at);
        }
    }

    pub(in crate::exchange::store) fn begin_inbound_dispatch(&mut self) -> Option<(u32, Body)> {
        let Flow::Inbound(inbound_state) = &mut self.flow else {
            return None;
        };

        match std::mem::replace(inbound_state, InboundState::Complete) {
            InboundState::Ready {
                connection,
                body,
                deadline,
            } => {
                *inbound_state = InboundState::HandlerActive {
                    connection,
                    deadline,
                };

                Some((self.type_id, body))
            }
            other => {
                *inbound_state = other;

                None
            }
        }
    }
}
