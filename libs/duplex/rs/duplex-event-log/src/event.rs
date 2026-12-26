use duplex_core::{ErrorCode, Role};
use duplex_transport::{EventKind, OpeningState, TransportEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum LogLevel {
    Information,
    #[default]
    Warning,
}

impl LogEvent {
    pub fn level(self) -> LogLevel {
        match self.kind {
            EventKind::TransportEnded(TransportEnd {
                reason: ErrorCode::ClosedChannel,
                failure: None,
            })
            | EventKind::SessionActivated { .. }
            | EventKind::SessionEnded(_)
            | EventKind::Recovered => LogLevel::Information,
            EventKind::ChannelClosed(ErrorCode::Overload)
            | EventKind::TransportEnded(_)
            | EventKind::OpeningFailed(_)
            | EventKind::HandshakeRefused(_)
            | EventKind::Unhealthy => LogLevel::Warning,
            EventKind::ChannelClosed(_) => LogLevel::Information,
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
    pub phase: Option<OpeningState>,
}
