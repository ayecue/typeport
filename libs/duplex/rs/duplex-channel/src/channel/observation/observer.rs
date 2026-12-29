use std::any::Any;
use std::fmt::Debug;
use std::rc::Rc;

use duplex_core::{ErrorCode, Role};
use duplex_transport::{Busy, HandshakeState, Observation};

use crate::Health;

pub trait ChannelObserverFactory: Debug + Send + Sync + 'static {
    fn create(&self, channel: u32, role: Role) -> Rc<dyn ChannelObserver>;
}

/// Owner-thread updates must not re-enter Channel, invoke callbacks or perform I/O.
pub trait ChannelObserver: Any {
    fn record(&self, fact: ChannelFact);
    fn begin_end(&self, reason: ErrorCode, occupancy: ChannelOccupancy);
    fn finish(&self);
}

impl dyn ChannelObserver {
    pub(crate) fn publish(&self, fact: ChannelFact) {
        duplex_transport::ObservationScope::publish(|| self.record(fact));
    }
}

pub trait ObservedChannel {
    fn observation(&self) -> Option<Observation<ChannelOccupancy>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelFact {
    Activated,
    Retired,
    HealthPublished(Health),
    OverloadReturned,
    OverloadClosed,
    InvalidNotification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelOccupancy {
    pub handshake_state: Result<HandshakeState, Busy>,
    pub preconnection_messages: Result<usize, Busy>,
    pub outbound_requests: Result<usize, Busy>,
    pub inbound_requests: Result<usize, Busy>,
    pub awaiting_credit: Option<Result<usize, Busy>>,
}
