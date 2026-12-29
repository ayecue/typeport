use duplex_core::{ErrorCode, Role};
use duplex_transport::{EventKind, HandshakeState, TransportEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum LogLevel {
    Information,
    #[default]
    Warning,
}

impl LogEvent {
    pub fn level(self) -> LogLevel {
        match self.kind {
            EventKind::TransportEnd(TransportEnd {
                reason: ErrorCode::ClosedChannel,
                failure: None,
            })
            | EventKind::SessionActivation { .. }
            | EventKind::SessionEnd(_)
            | EventKind::HealthRecovery => LogLevel::Information,
            EventKind::ChannelClosure(ErrorCode::Overload)
            | EventKind::TransportEnd(_)
            | EventKind::HandshakeFailure(_)
            | EventKind::HandshakeRefusal(_)
            | EventKind::HealthDegradation => LogLevel::Warning,
            EventKind::ChannelClosure(_) => LogLevel::Information,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogEvent {
    pub sequence: u64,
    pub kind: EventKind,
    pub channel: Option<u32>,
    pub role: Option<Role>,
    pub session: Option<u64>,
    pub phase: Option<HandshakeState>,
}

#[cfg(test)]
#[path = "tests/event.rs"]
mod tests;
