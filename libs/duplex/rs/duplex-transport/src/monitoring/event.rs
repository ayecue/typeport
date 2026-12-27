use std::any::Any;
use std::fmt::Debug;
use std::rc::Rc;

use super::TransportEnd;
use crate::{ErrorCode, Role, Version};

pub trait EventSinkFactory: Debug + Send + Sync + 'static {
    fn create(&self) -> Rc<dyn EventSink>;
}

pub trait EventSink: Any {
    fn bind(self: Rc<Self>, channel: u32, role: Role) -> Box<dyn RouteEvents>;
    fn begin_end(&self, end: TransportEnd);
    fn finish(&self);
}

pub trait RouteEvents {
    fn record(&self, phase: HandshakeState, kind: EventKind);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeState {
    Idle,
    InFlight,
    Validating,
    Processing,
    Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    SessionActivation { core: Version, protocol: Version },
    SessionEnd(ErrorCode),
    ChannelClosure(ErrorCode),
    HandshakeFailure(ErrorCode),
    HandshakeRefusal(ErrorCode),
    HealthDegradation,
    HealthRecovery,
    TransportEnd(TransportEnd),
}
