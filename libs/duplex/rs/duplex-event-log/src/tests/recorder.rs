use std::any::Any;
use std::rc::Rc;

use duplex_core::{ErrorCode, Role, Version};
use duplex_transport::{
    EventKind, EventSink, EventSinkFactory, FailureCategory, HandshakeState, TransportEnd,
    TransportOptions,
};

use crate::recorder::{EventLog, Factory};
use crate::{EventLogOptions, InvalidLogCapacity, LogEvent, LogLevel, LogReader};

#[test]
fn should_accept_capacities_from_one_to_1024_only() {
    for capacity in [0, 1025, usize::MAX] {
        assert_eq!(
            TransportOptions::default()
                .with_logger(LogLevel::Warning, capacity)
                .expect_err("invalid capacity is rejected"),
            InvalidLogCapacity
        );
    }

    for capacity in [1, 2, 1023, 1024] {
        assert!(
            TransportOptions::default()
                .with_logger(LogLevel::Information, capacity)
                .is_ok()
        );
    }

    assert_eq!(
        InvalidLogCapacity.to_string(),
        "log capacity must be between 1 and 1024"
    );
}

#[test]
fn should_create_independent_event_logs_from_the_factory() {
    let factory = Factory {
        filter: LogLevel::Information,
        capacity: 4,
    };
    let first_sink = factory.create();
    let second_sink = factory.create();

    assert!(!Rc::ptr_eq(&first_sink, &second_sink));

    let first_any: Rc<dyn Any> = first_sink;
    let second_any: Rc<dyn Any> = second_sink;
    let first_log = first_any
        .downcast::<EventLog>()
        .expect("factory creates EventLog");
    let second_log = second_any
        .downcast::<EventLog>()
        .expect("factory creates EventLog");

    Rc::clone(&first_log)
        .bind(7, Role::Client)
        .record(HandshakeState::Success, EventKind::HealthDegradation);

    let mut first_reader = LogReader(Rc::clone(&first_log));
    let second_reader = LogReader(second_log);

    assert_eq!(first_reader.unread_events(), 1);
    assert_eq!(second_reader.unread_events(), 0);
    assert_eq!(first_reader.read(10)[0].channel, Some(7));
    assert_eq!(first_reader.unread_events(), 0);
}

#[test]
fn should_evict_oldest_entries_and_saturate_sequence_and_lost_counters() {
    let log = EventLog::new(LogLevel::Information, 3);
    let route = Rc::clone(&log).bind(4, Role::Provider);
    let mut reader = LogReader(Rc::clone(&log));
    let activated = EventKind::SessionActivation {
        core: Version { major: 1, minor: 0 },
        protocol: Version { major: 1, minor: 0 },
    };

    for phase in [
        HandshakeState::Idle,
        HandshakeState::InFlight,
        HandshakeState::Validating,
        HandshakeState::Processing,
    ] {
        route.record(phase, activated);
    }

    assert_eq!(reader.unread_events(), 3);
    assert_eq!(reader.lost_events(), 1);
    assert_eq!(
        reader.read(1),
        vec![LogEvent {
            sequence: 2,
            kind: activated,
            channel: Some(4),
            role: Some(Role::Provider),
            session: None,
            phase: Some(HandshakeState::InFlight),
        }]
    );
    assert_eq!(reader.unread_events(), 2);
    assert_eq!(reader.read(0), Vec::new());
    assert_eq!(reader.unread_events(), 2);
    assert_eq!(reader.read(usize::MAX).len(), 2);
    assert_eq!(reader.unread_events(), 0);
    assert_eq!(reader.read(10), Vec::new());

    log.eviction_count.set(u64::MAX);
    log.sequence.set(u64::MAX);
    route.record(HandshakeState::Success, activated);
    route.record(HandshakeState::Success, EventKind::HealthRecovery);

    assert_eq!(reader.lost_events(), u64::MAX);
    assert_eq!(
        reader
            .read(10)
            .iter()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        vec![u64::MAX, u64::MAX]
    );
}

#[test]
fn should_filter_levels_without_advancing_global_sequence_but_track_session_sequence() {
    let log = EventLog::new(LogLevel::Warning, 10);
    let client = Rc::clone(&log).bind(5, Role::Client);
    let provider = Rc::clone(&log).bind(6, Role::Provider);
    let mut reader = LogReader(Rc::clone(&log));
    let activated = EventKind::SessionActivation {
        core: Version { major: 1, minor: 0 },
        protocol: Version { major: 1, minor: 0 },
    };

    client.record(HandshakeState::InFlight, activated);
    client.record(HandshakeState::Success, activated);
    assert_eq!(reader.unread_events(), 0);
    assert_eq!(reader.lost_events(), 0);

    client.record(
        HandshakeState::Success,
        EventKind::ChannelClosure(ErrorCode::Overload),
    );
    provider.record(HandshakeState::Success, EventKind::HealthDegradation);
    client.record(
        HandshakeState::InFlight,
        EventKind::HandshakeFailure(ErrorCode::Timeout),
    );

    let entries = reader.read(10);

    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].sequence, 1);
    assert_eq!(entries[0].session, Some(2));
    assert_eq!(entries[0].channel, Some(5));
    assert_eq!(entries[0].role, Some(Role::Client));
    assert_eq!(entries[1].sequence, 2);
    assert_eq!(entries[1].session, Some(0));
    assert_eq!(entries[1].channel, Some(6));
    assert_eq!(entries[1].role, Some(Role::Provider));
    assert_eq!(entries[2].sequence, 3);
    assert_eq!(entries[2].session, None);
    assert_eq!(entries[2].phase, Some(HandshakeState::InFlight));
}

#[test]
fn should_record_terminal_details_once_and_respect_filter_and_last_handle() {
    let unstarted = EventLog::new(LogLevel::Warning, 4);
    let idle_reader = LogReader(Rc::clone(&unstarted));

    unstarted.finish();
    assert_eq!(unstarted.end_details.get(), None);
    assert_eq!(idle_reader.unread_events(), 0);
    assert!(!idle_reader.is_finished());
    drop(unstarted);
    assert!(idle_reader.is_finished());

    let filtered = EventLog::new(LogLevel::Warning, 4);
    let filtered_reader = LogReader(Rc::clone(&filtered));
    let clean_end = TransportEnd {
        reason: ErrorCode::ClosedChannel,
        failure: None,
    };

    filtered.begin_end(clean_end);
    assert_eq!(filtered_reader.end_details(), Some(clean_end));
    assert!(!filtered_reader.is_finished());

    filtered.finish();
    assert!(filtered_reader.is_finished());
    assert_eq!(filtered_reader.end_details(), Some(clean_end));
    assert_eq!(filtered_reader.unread_events(), 0);

    let log = EventLog::new(LogLevel::Information, 4);
    let route = Rc::clone(&log).bind(1, Role::Client);
    let mut reader = LogReader(Rc::clone(&log));
    let loss_end = TransportEnd {
        reason: ErrorCode::ConnectionLoss,
        failure: Some(FailureCategory::Write),
    };

    route.record(
        HandshakeState::Success,
        EventKind::TransportEnd(TransportEnd {
            reason: ErrorCode::ClosedChannel,
            failure: None,
        }),
    );
    log.begin_end(loss_end);
    log.finish();
    log.finish();
    route.record(HandshakeState::Success, EventKind::HealthDegradation);

    assert!(reader.is_finished());
    assert_eq!(reader.end_details(), Some(loss_end));

    let entries = reader.read(10);

    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[1],
        LogEvent {
            sequence: 2,
            kind: EventKind::TransportEnd(loss_end),
            channel: None,
            role: None,
            session: None,
            phase: None,
        }
    );
}
