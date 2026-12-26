use duplex_channel::{ChannelOccupancy, Health};
use duplex_core::{ErrorCode, Role};
use duplex_transport::{Busy, OpeningState};

use super::counter::Counter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SampleState {
    #[default]
    Live,
    /// Gauges are frozen at entry to teardown.
    Ending,
    /// Counters are final; gauges still describe entry to teardown.
    Ended,
    Detached,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelGauges {
    pub opening_state: Result<OpeningState, Busy>,
    pub health: Health,
    pub preconnection_messages: Result<usize, Busy>,
    pub outbound_requests: Result<usize, Busy>,
    pub inbound_requests: Result<usize, Busy>,
    pub waiting_for_credit: Option<Result<usize, Busy>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelMetrics {
    pub channel: u32,
    pub role: Role,
    pub state: SampleState,
    pub close_reason: Option<ErrorCode>,
    pub gauges: Option<ChannelGauges>,
    pub saturated: bool,
    /// Also the local session sequence; unaffected by replay or reuse of a connection ID.
    pub sessions_started: u64,
    pub sessions_ended: u64,
    pub overload_returns: u64,
    pub overload_closes: u64,
    pub invalid_notifications: u64,
}

impl ChannelMetrics {
    pub(crate) fn new(channel: u32, role: Role) -> Self {
        Self {
            channel,
            role,
            state: SampleState::Live,
            close_reason: None,
            gauges: None,
            saturated: false,
            sessions_started: 0,
            sessions_ended: 0,
            overload_returns: 0,
            overload_closes: 0,
            invalid_notifications: 0,
        }
    }

    pub(crate) fn activate(&mut self) {
        Counter::add(&mut self.sessions_started, 1, &mut self.saturated);
    }

    pub(crate) fn retire(&mut self) {
        Counter::add(&mut self.sessions_ended, 1, &mut self.saturated);
    }

    pub(crate) fn return_overload(&mut self) {
        Counter::add(&mut self.overload_returns, 1, &mut self.saturated);
    }

    pub(crate) fn close_overload(&mut self) {
        Counter::add(&mut self.overload_closes, 1, &mut self.saturated);
    }

    pub(crate) fn reject_notification(&mut self) {
        Counter::add(&mut self.invalid_notifications, 1, &mut self.saturated);
    }
}

impl ChannelGauges {
    pub(crate) fn new(occupancy: ChannelOccupancy, health: Health) -> Self {
        Self {
            opening_state: occupancy.opening_state,
            health,
            preconnection_messages: occupancy.preconnection_messages,
            outbound_requests: occupancy.outbound_requests,
            inbound_requests: occupancy.inbound_requests,
            waiting_for_credit: occupancy.waiting_for_credit,
        }
    }
}
