use std::time::Duration;

use duplex_core::ConnectionId;

use crate::codec::Body;
use crate::exchange::store::entry::Entry;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::{InboundState, TimeoutState};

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
            Flow::Inbound(InboundState::Ready { deadline, .. }) => deadline,
            Flow::Inbound(InboundState::HandlerActive {
                timeout: Some(TimeoutState::At(at)),
                ..
            }) => Some(at),
            _ => None,
        }
    }

    pub(in crate::exchange::store) fn record_activity(
        &mut self,
        now: Duration,
        interval: Duration,
    ) {
        match &mut self.flow {
            Flow::Inbound(InboundState::Ready { deadline, .. }) => *deadline = Some(now + interval),
            Flow::Inbound(InboundState::HandlerActive { timeout, .. }) => {
                // Request items may still arrive while the response waits for credit.
                *timeout = Some(match timeout {
                    Some(TimeoutState::CreditWait { .. }) => {
                        TimeoutState::CreditWait { budget: interval }
                    }
                    _ => TimeoutState::At(now + interval),
                });
            }
            _ => {}
        }
    }

    pub(in crate::exchange::store) fn pause_timeout(&mut self, now: Duration) {
        if self.awaits_output_credit()
            && let Flow::Inbound(InboundState::HandlerActive {
                timeout: Some(timeout),
                ..
            }) = &mut self.flow
            && let TimeoutState::At(at) = *timeout
        {
            *timeout = TimeoutState::CreditWait {
                budget: at.saturating_sub(now),
            };
        }
    }

    pub(in crate::exchange::store) fn timeout_budget(&self) -> Option<Duration> {
        match self.flow {
            Flow::Inbound(InboundState::HandlerActive {
                timeout: Some(TimeoutState::CreditWait { budget }),
                ..
            }) => Some(budget),
            _ => None,
        }
    }

    pub(in crate::exchange::store) fn resume_timeout(&mut self, now: Duration) -> Option<Duration> {
        let budget = self.timeout_budget()?;

        if self.awaits_output_credit() {
            return None;
        }

        let at = now + budget;

        if let Flow::Inbound(InboundState::HandlerActive { timeout, .. }) = &mut self.flow {
            *timeout = Some(TimeoutState::At(at));
        }

        Some(at)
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
                    timeout: deadline.map(TimeoutState::At),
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
