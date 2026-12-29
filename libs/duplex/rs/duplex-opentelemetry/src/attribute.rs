use duplex_core::{ErrorCode, Role};
use duplex_event_log::{EventKind, LogEvent, LogLevel};
use duplex_transport::{FailureCategory, HandshakeState};
use opentelemetry::KeyValue;

pub(super) struct Attribute;

impl Attribute {
    pub(super) fn role(role: Role) -> KeyValue {
        KeyValue::new(
            "typeport.duplex.role",
            match role {
                Role::Client => "client",
                Role::Provider => "provider",
            },
        )
    }

    pub(super) fn reason(code: ErrorCode) -> &'static str {
        match code {
            ErrorCode::ClosedChannel => "closed_channel",
            ErrorCode::Timeout => "timeout",
            ErrorCode::VersionMismatch => "version_mismatch",
            ErrorCode::Busy => "busy",
            ErrorCode::ConnectionLoss => "connection_loss",
            ErrorCode::Panic => "panic",
            ErrorCode::UnhandledMessage => "unhandled_message",
            ErrorCode::DroppedMessage => "dropped_message",
            ErrorCode::HandlerFailure => "handler_failure",
            ErrorCode::MalformedMessage => "malformed_message",
            ErrorCode::UnsupportedVersion => "unsupported_version",
            ErrorCode::Denial => "denial",
            ErrorCode::Cancellation => "cancellation",
            ErrorCode::Insecure => "insecure",
            ErrorCode::Overload => "overload",
            ErrorCode::Invalid => "invalid",
        }
    }

    fn failure_category(category: FailureCategory) -> &'static str {
        match category {
            FailureCategory::Read => "read",
            FailureCategory::Write => "write",
            FailureCategory::Flush => "flush",
            FailureCategory::Framing => "framing",
            FailureCategory::Security => "security",
        }
    }

    fn phase(state: HandshakeState) -> &'static str {
        match state {
            HandshakeState::Idle => "idle",
            HandshakeState::InFlight => "in_flight",
            HandshakeState::Validating => "validating",
            HandshakeState::Processing => "processing",
            HandshakeState::Success => "success",
        }
    }

    pub(super) fn event(event: LogEvent) -> Vec<KeyValue> {
        let level = match event.level() {
            LogLevel::Information => "information",
            LogLevel::Warning => "warning",
        };
        let (reason, failure) = match event.kind {
            EventKind::SessionEnd(reason)
            | EventKind::ChannelClosure(reason)
            | EventKind::HandshakeFailure(reason)
            | EventKind::HandshakeRefusal(reason) => (Some(reason), None),
            EventKind::TransportEnd(end) => (Some(end.reason), end.failure),
            EventKind::SessionActivation { .. }
            | EventKind::HealthDegradation
            | EventKind::HealthRecovery => (None, None),
        };

        [
            Some(KeyValue::new("typeport.duplex.level", level)),
            event.role.map(Self::role),
            reason.map(|code| KeyValue::new("typeport.duplex.reason", Self::reason(code))),
            failure.map(|category| {
                KeyValue::new(
                    "typeport.duplex.failure_category",
                    Self::failure_category(category),
                )
            }),
            event
                .phase
                .map(|phase| KeyValue::new("typeport.duplex.handshake_state", Self::phase(phase))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
