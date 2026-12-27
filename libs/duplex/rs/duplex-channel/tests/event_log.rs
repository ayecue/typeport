use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_event_log::{EventLogExt, EventLogOptions, LogLevel};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_transport::{EventKind, FailureCategory, TransportOptions};

use crate::support::lifecycle::LifecycleDriver;

#[test]
fn should_keep_credentials_and_application_denials_out_of_both_transcripts() {
    use duplex_client::Client;
    use duplex_provider::Provider;
    use duplex_test_support::ManualScheduler;
    use duplex_test_support::fixtures::Directory;
    use duplex_test_support::fixtures::login_client::{Credentials, Member};
    use duplex_test_support::fixtures::login_provider::{Service, ServiceRouter};

    use crate::support::local::Local;

    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 8)
        .unwrap();
    let transcripts = [("ada", "token-one"), ("other-user", "token-two")].map(|(user, token)| {
        let clock = ManualScheduler::default();
        let (near, far) =
            Local::create_pair_with_options(clock.clone(), options.clone(), options.clone());
        let config = ChannelOptions::without_health_checks();
        let mut provider = Provider::<Service, _>::new(&far, config.clone());

        Directory.attach(&mut provider);

        let _service = provider.listen().unwrap();

        // Deliver Listen before attaching the client. A crossed Listen causes a second Open.
        LifecycleDriver::drain_tasks(&clock);

        let member = Client::<Member, _>::new(&near, config)
            .open(&Credentials {
                user: user.into(),
                token: token.into(),
            })
            .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        let reason = member.close_reason().unwrap();
        let client = near.take_log_reader().unwrap().read(8);
        let server = far.take_log_reader().unwrap().read(8);

        assert_eq!((client.len(), server.len()), (1, 1));
        assert_eq!(client[0].kind, EventKind::HandshakeFailure(reason));
        assert_eq!(server[0].kind, EventKind::HandshakeRefusal(reason));

        (client, server)
    });

    // UnknownUser and WrongToken have different application payloads.
    assert_eq!(transcripts[0], transcripts[1]);
}

#[test]
fn should_record_only_current_health_changes_and_ignore_busy_replies() {
    use duplex_core::{HealthCheck, HealthCheckSetting};
    use duplex_test_support::frames::Frame;

    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 16)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                unhealthy_threshold: 0,
                close_threshold: 8,
                ..HealthCheck::DEFAULT
            })),
            ..ChannelOptions::default()
        },
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let driver = transport.driver();

    driver.open_calculator(8);
    driver.open_calculator(8);
    driver.open_calculator(9);
    channel.check();
    channel.check();
    driver.receive_calculator(2, Frame::Pong);
    driver.receive_calculator(1, Frame::Pong);
    driver.receive_calculator(1, Frame::Pong);

    let events = transport.take_log_reader().unwrap().read(16);

    assert_eq!(events.len(), 3);
    assert!(matches!(
        events[0].kind,
        EventKind::SessionActivation { .. }
    ));
    assert_eq!(events[1].kind, EventKind::HealthDegradation);
    assert_eq!(events[2].kind, EventKind::HealthRecovery);
}

#[test]
fn should_classify_a_handshake_failure_by_transition_even_when_reasons_match() {
    use duplex_test_support::fixtures::calculator_client::{Calculation, User};
    use duplex_test_support::frames::{Frame, Version};

    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 8)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let config = ChannelOptions::without_health_checks();
    let refused = duplex_client::Client::<User, _>::new(&transport, config.clone())
        .connect()
        .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().receive_slice(
        <Calculation as duplex_core::Protocol>::CHANNEL_ID,
        duplex_core::Role::Provider,
        0,
        vec![Frame::Refuse {
            id: 0,
            reason: ErrorCode::ClosedChannel.into(),
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            majors: vec![1],
            payload: vec![],
        }],
    );
    assert_eq!(refused.close_reason(), Some(ErrorCode::ClosedChannel));

    let closed = duplex_client::Client::<User, _>::new(&transport, config)
        .connect()
        .unwrap();

    closed.close(ErrorCode::ClosedChannel);

    let events = transport.take_log_reader().unwrap().read(8);

    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0].kind,
        EventKind::HandshakeFailure(ErrorCode::ClosedChannel)
    );
    assert_eq!(
        events[1].kind,
        EventKind::ChannelClosure(ErrorCode::ClosedChannel)
    );
}

#[test]
fn should_ignore_client_retries_and_report_one_timeout() {
    use duplex_core::{HealthCheck, HealthCheckSetting};
    use duplex_test_support::fixtures::calculator_client::User;

    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 8)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let client = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                close_threshold: 2,
                ..HealthCheck::DEFAULT
            })),
            ..ChannelOptions::default()
        },
    )
    .connect()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    for _ in 0..5 {
        client.check();
        LifecycleDriver::drain_tasks(&clock);
    }

    let events = transport.take_log_reader().unwrap().read(8);

    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].kind,
        EventKind::HandshakeFailure(ErrorCode::Timeout)
    );
    assert_eq!(events[0].session, None);
}

#[test]
fn should_limit_the_log_to_one_reader_and_preserve_the_first_failure() {
    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 2)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    transport.driver().open_calculator(7);

    let weak = transport.downgrade();

    weak.handle_failure(ErrorCode::ConnectionLoss, FailureCategory::Read);
    weak.handle_failure(ErrorCode::ConnectionLoss, FailureCategory::Write);

    let mut reader = transport.take_log_reader().unwrap();

    assert!(transport.take_log_reader().is_none());
    drop(channel);
    drop(transport);
    assert!(weak.upgrade().is_none());
    assert_eq!(reader.lost_events(), 2);
    assert_eq!(reader.unread_events(), 2);
    assert_eq!(reader.read(0), []);

    let close = reader.read(1)[0];

    assert_eq!(close.sequence, 3);
    assert_eq!(
        close.kind,
        EventKind::ChannelClosure(ErrorCode::ConnectionLoss)
    );
    assert_eq!(close.session, Some(1));

    let end = reader.end_details().unwrap();

    assert_eq!(end.failure, Some(FailureCategory::Read));

    let last = reader.read(usize::MAX)[0];

    assert_eq!(last.sequence, 4);
    assert_eq!(last.kind, EventKind::TransportEnd(end));
    assert_eq!(reader.unread_events(), 0);
}

#[test]
fn should_filter_before_eviction_and_keep_filtered_end() {
    let options = TransportOptions::new();

    for capacity in [0, 1025] {
        assert!(
            options
                .clone()
                .with_logger(LogLevel::Warning, capacity)
                .is_err()
        );
    }

    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        options.with_logger(LogLevel::Warning, 1).unwrap(),
    );
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    channel.close(ErrorCode::Overload);
    transport
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::ClosedChannel);

    let mut reader = transport.take_log_reader().unwrap();

    assert_eq!(reader.lost_events(), 0);
    assert_eq!(
        reader.read(1)[0].kind,
        EventKind::ChannelClosure(ErrorCode::Overload)
    );
    assert_eq!(
        reader.end_details().unwrap().reason,
        ErrorCode::ClosedChannel
    );
}

#[test]
fn should_record_activation_before_reentrant_close() {
    let options = TransportOptions::new()
        .with_logger(LogLevel::Information, 8)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let weak = transport.downgrade();

    channel.subscribe_ack(move |_| weak.handle_disconnect());
    transport.driver().open_calculator(7);

    let events = transport.take_log_reader().unwrap().read(8);

    assert!(matches!(
        events[0].kind,
        EventKind::SessionActivation { .. }
    ));
    assert!(matches!(events[1].kind, EventKind::SessionEnd(_)));
    assert!(matches!(events[2].kind, EventKind::ChannelClosure(_)));
    assert!(matches!(events[3].kind, EventKind::TransportEnd(_)));
}

#[test]
fn should_publish_client_activation_and_health_before_hooks_with_only_the_log() {
    use std::cell::RefCell;

    use duplex_channel::Health;
    use duplex_core::{HealthCheck, HealthCheckSetting, Protocol};
    use duplex_test_support::fixtures::calculator_client::{Calculation, User};

    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new()
            .with_logger(LogLevel::Information, 8)
            .unwrap(),
    );
    let reader = Rc::new(RefCell::new(transport.take_log_reader().unwrap()));
    let client = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                unhealthy_threshold: 0,
                close_threshold: 8,
                ..HealthCheck::DEFAULT
            })),
            ..ChannelOptions::default()
        },
    )
    .connect()
    .unwrap();

    client.subscribe_ack({
        let reader = Rc::clone(&reader);

        move |_| {
            let activation = reader.borrow_mut().read(1)[0];

            assert!(matches!(
                activation.kind,
                EventKind::SessionActivation { .. }
            ));
            assert_eq!(activation.session, Some(1));
        }
    });
    client.subscribe_health({
        let reader = Rc::clone(&reader);

        move |health| {
            let transition = reader.borrow_mut().read(1)[0];

            assert_eq!(health, Health::Unhealthy);
            assert_eq!(transition.kind, EventKind::HealthDegradation);
            assert_eq!(transition.session, Some(1));
        }
    });
    LifecycleDriver::drain_tasks(&clock);
    transport
        .driver()
        .acknowledge_calculator(Calculation::VERSION.minor);
    client.check();
    client.check();
    assert_eq!(client.health(), Health::Unhealthy);
    assert_eq!(reader.borrow().unread_events(), 0);
}

#[test]
fn should_advance_session_numbers_on_relisten_even_when_activation_is_filtered() {
    use duplex_test_support::frames::Frame;

    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new()
            .with_logger(LogLevel::Warning, 1)
            .unwrap(),
    );
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    transport.driver().receive_calculator(
        1,
        Frame::Close {
            reason: ErrorCode::Timeout.into(),
        },
    );
    transport.driver().open_calculator(7);
    channel.close(ErrorCode::Overload);

    let mut reader = transport.take_log_reader().unwrap();
    let close = reader.read(1)[0];

    assert_eq!(close.kind, EventKind::ChannelClosure(ErrorCode::Overload));
    assert_eq!(close.session, Some(2));
    assert_eq!(reader.lost_events(), 0);
}
