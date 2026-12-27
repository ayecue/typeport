use duplex_core::{ErrorCode, Version};
use duplex_transport::{FailureCategory, TransportEnd};

use crate::{EventKind, LogEvent, LogLevel};

#[test]
fn should_default_to_warning_and_order_information_below_warning() {
    assert_eq!(LogLevel::default(), LogLevel::Warning);
    assert!(LogLevel::Information < LogLevel::Warning);
}

#[test]
fn should_classify_event_levels_by_kind_and_end_failure() {
    let clean_close = TransportEnd {
        reason: ErrorCode::ClosedChannel,
        failure: None,
    };
    let read_close = TransportEnd {
        reason: ErrorCode::ClosedChannel,
        failure: Some(FailureCategory::Read),
    };
    let loss = TransportEnd {
        reason: ErrorCode::ConnectionLoss,
        failure: None,
    };
    let activated = EventKind::SessionActivation {
        core: Version { major: 1, minor: 0 },
        protocol: Version { major: 2, minor: 1 },
    };

    for kind in [
        activated,
        EventKind::SessionEnd(ErrorCode::ClosedChannel),
        EventKind::SessionEnd(ErrorCode::Overload),
        EventKind::HealthRecovery,
        EventKind::ChannelClosure(ErrorCode::ClosedChannel),
        EventKind::ChannelClosure(ErrorCode::Busy),
        EventKind::TransportEnd(clean_close),
    ] {
        let event = LogEvent {
            sequence: 1,
            kind,
            channel: None,
            role: None,
            session: None,
            phase: None,
        };

        assert_eq!(event.level(), LogLevel::Information, "kind: {kind:?}");
    }

    for kind in [
        EventKind::ChannelClosure(ErrorCode::Overload),
        EventKind::TransportEnd(read_close),
        EventKind::TransportEnd(loss),
        EventKind::HandshakeFailure(ErrorCode::Timeout),
        EventKind::HandshakeRefusal(ErrorCode::VersionMismatch),
        EventKind::HealthDegradation,
    ] {
        let event = LogEvent {
            sequence: 1,
            kind,
            channel: Some(1),
            role: None,
            session: None,
            phase: None,
        };

        assert_eq!(event.level(), LogLevel::Warning, "kind: {kind:?}");
    }
}
