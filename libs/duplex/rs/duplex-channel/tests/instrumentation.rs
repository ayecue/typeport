use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_event_log::{EventLogExt, EventLogOptions};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_transport::{Driver, Security, SecurityRole, Transport, TransportOptions};

use crate::support::collectors::Collectors;
use crate::support::end_of_stream::EndOfStreamFixture;
use crate::support::lifecycle::LifecycleDriver;
use crate::support::observation::PanickingCollector;
use crate::support::security::HandshakeDriver;
use crate::support::teardown::TeardownFixture;

#[test]
fn should_finish_every_collector_and_resume_the_first_teardown_panic() {
    use duplex_core::Role;
    use duplex_transport::{FailureCategory, Submission};

    use crate::support::CHANNEL;

    const CALLS: &[&str] = &[
        "write failed",
        "transport begin",
        "events begin",
        "driver",
        "channel begin",
        "retired",
        "session ended",
        "channel closed",
        "close callback",
        "channel finish",
        "events finish",
        "transport finish",
    ];

    for (index, first) in CALLS.iter().enumerate() {
        let collector = PanickingCollector::new(&CALLS[index..]);
        let options = TransportOptions::new()
            .with_observer(collector.clone())
            .with_event_sink(collector.clone());
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
        let config = ChannelOptions::without_health_checks().with_observer(collector.clone());
        let calculator = duplex_provider::Provider::<Calculator, _>::new(&transport, config)
            .listen()
            .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        transport.driver().open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);
        transport.driver().set_end_hook({
            let collector = collector.clone();

            move || collector.record_call("driver")
        });
        calculator.subscribe_close({
            let collector = collector.clone();

            move |_| collector.record_call("close callback")
        });
        transport
            .driver()
            .set_submit_hook(|_, _| Submission::Pending);

        let _response = calculator
            .send(
                &duplex_test_support::fixtures::calculator_provider::Confirm {
                    question: "continue?".into(),
                },
            )
            .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        let weak = transport.downgrade();
        let payload = TeardownFixture::catch(|| {
            weak.fail_write(transport.driver().sequence(), FailureCategory::Write);
        });

        TeardownFixture::assert_message(&*payload, first);
        weak.handle_disconnect();
        assert_eq!(collector.calls(), CALLS);
        assert_eq!(calculator.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(!transport.has_channel(CHANNEL, Role::Provider));
    }
}

#[test]
fn should_complete_local_close_after_an_overload_observer_panics() {
    use duplex_core::Role;

    use crate::support::CHANNEL;

    let (transport, _) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let observer = PanickingCollector::new(&["overload closed", "channel begin", "channel finish"]);
    let config = ChannelOptions::without_health_checks().with_observer(observer.clone());
    let calculator = duplex_provider::Provider::<Calculator, _>::new(&transport, config)
        .listen()
        .unwrap();
    let payload = TeardownFixture::catch(|| calculator.close(ErrorCode::Overload));

    TeardownFixture::assert_message(&*payload, "overload closed");
    assert_eq!(
        observer.calls(),
        ["overload closed", "channel begin", "channel finish"]
    );
    assert_eq!(calculator.close_reason(), Some(ErrorCode::Overload));
    assert!(!transport.has_channel(CHANNEL, Role::Provider));
}

#[test]
fn should_finalize_metrics_when_the_event_sink_panics() {
    for failures in [&["events begin", "events finish"][..], &["events finish"]] {
        let sink = PanickingCollector::new(failures);
        let options = TransportOptions::new()
            .with_metrics()
            .with_event_sink(sink.clone());
        let (transport, _, first, second) = TeardownFixture::create_sessions(options);
        let payload = TeardownFixture::catch(|| transport.downgrade().handle_disconnect());

        TeardownFixture::assert_message(&*payload, failures[0]);
        assert_eq!(transport.driver().end_calls(), 1);
        assert_eq!(first.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(sink.calls().last(), Some(&"events finish"));
        TeardownFixture::assert_monitoring(&transport, &second);
    }
}

#[test]
fn should_finish_logging_after_an_observer_panics_during_deferred_disconnect() {
    let observer = PanickingCollector::new(&["transport begin", "transport finish"]);
    let options = TransportOptions::new()
        .with_observer(observer.clone())
        .with_logging(duplex_event_log::LogLevel::Information, 16)
        .unwrap();
    let fixture = EndOfStreamFixture::create(options);
    let log = fixture.transport.take_log_reader().unwrap();

    fixture.receive_fragment();
    fixture.receive_log_and_close();

    let payload = TeardownFixture::catch(|| fixture.transport.downgrade().handle_end_of_stream());

    TeardownFixture::assert_message(&*payload, "transport begin");
    assert!(!log.is_finished());
    assert_eq!(log.end_details(), fixture.transport.end_details());
    assert_eq!(
        fixture.tracker.close_reason(),
        Some(ErrorCode::ConnectionLoss)
    );

    let payload = TeardownFixture::catch(|| LifecycleDriver::drain_tasks(&fixture.clock));

    TeardownFixture::assert_message(&*payload, "transport finish");
    assert_eq!(observer.calls(), ["transport begin", "transport finish"]);
    assert!(log.is_finished());
    assert_eq!(fixture.transport.driver().end_calls(), 1);
    assert_eq!(
        fixture.calculator.close_reason(),
        Some(ErrorCode::ConnectionLoss)
    );
}

#[test]
fn should_enable_the_two_readers_independently_on_the_same_driver_pair() {
    use duplex_event_log::LogLevel;
    use duplex_test_support::ManualScheduler;

    use crate::support::local::Local;

    let (near, far) = Local::create_pair_with_options(
        ManualScheduler::default(),
        TransportOptions::new().with_metrics(),
        TransportOptions::new()
            .with_logging(LogLevel::Information, 2)
            .unwrap(),
    );

    assert!(near.metrics().is_some());
    assert!(near.take_log_reader().is_none());
    assert!(far.metrics().is_none());
    assert!(far.take_log_reader().is_some());
}

#[test]
fn should_record_only_the_committed_decision_across_open_and_capacity_retries() {
    use std::cell::RefCell;

    use duplex_core::{Protocol, Role};
    use duplex_test_support::fixtures::Directory;
    use duplex_test_support::fixtures::login_client::Member;
    use duplex_test_support::fixtures::login_provider::{Login, Service};
    use duplex_test_support::frames::Frame;

    use crate::support::lifecycle::MAX_BUFFERED_BYTES;

    let options = TransportOptions::new()
        .with_metrics()
        .with_logging(duplex_event_log::LogLevel::Information, 8)
        .unwrap();
    let frames = Rc::default();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::clone(&frames), options);
    let config = ChannelOptions::without_health_checks();
    let slot = Rc::new(RefCell::new(None));
    let mut provider =
        duplex_provider::Provider::<Service, _>::new(&transport, config.clone().with_metrics());

    provider.handle_connect({
        let slot = Rc::clone(&slot);

        move |_, pending| assert!(slot.replace(Some(pending)).is_none())
    });

    let service = provider.listen().unwrap();
    let member = duplex_client::Client::<Member, _>::new(&transport, config)
        .open(&Directory::create_credentials())
        .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let open = frames
        .take()
        .into_iter()
        .map(|(_, frame)| frame)
        .find(|frame| matches!(frame, Frame::Open { .. }))
        .unwrap();
    let driver = transport.driver();

    for _ in 0..2 {
        driver.receive_slice(Login::CHANNEL_ID, Role::Client, 0, vec![open.clone()]);
    }

    let reader = service.metrics().unwrap();

    assert_eq!(
        reader.read().gauges.unwrap().opening_state,
        Ok(duplex_transport::OpeningState::AwaitingDecision)
    );
    driver.set_pressure(MAX_BUFFERED_BYTES);
    drop(slot.take().unwrap());
    driver.receive_slice(Login::CHANNEL_ID, Role::Client, 0, vec![open]);
    assert!(slot.borrow().is_none());
    assert_eq!(
        reader.read().gauges.unwrap().opening_state,
        Ok(duplex_transport::OpeningState::AwaitingOutput)
    );

    let mut logs = transport.take_log_reader().unwrap();

    assert_eq!(logs.unread_events(), 0);
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);

    let refusal = frames
        .take()
        .into_iter()
        .map(|(_, frame)| frame)
        .find(|frame| matches!(frame, Frame::Refuse { .. }))
        .unwrap();

    for _ in 0..2 {
        driver.receive_slice(Login::CHANNEL_ID, Role::Provider, 0, vec![refusal.clone()]);
    }

    assert!(member.metrics().is_none());
    assert_eq!(member.close_reason(), Some(ErrorCode::DroppedMessage));
    assert_eq!(service.close_reason(), None);
    assert_eq!(
        reader.read().gauges.unwrap().opening_state,
        Ok(duplex_transport::OpeningState::Listening)
    );

    {
        use duplex_transport::EventKind;

        let events = logs.read(8);

        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0].kind,
            EventKind::HandshakeRefused(ErrorCode::DroppedMessage)
        );
        assert_eq!(
            events[1].kind,
            EventKind::OpeningFailed(ErrorCode::DroppedMessage)
        );
    }
}

#[test]
fn should_preserve_frames_and_task_order_while_discarding_invalid_traffic() {
    use duplex_test_support::fixtures::tracking_provider::Tracker;
    use duplex_test_support::frames::Frame;
    use duplex_transport::EventKind;

    use crate::support::lifecycle::MAX_BUFFERED_BYTES;

    Collectors::check_parity(|selection| {
        let (config, channel_options) = selection.create_options(8);
        let frames = Rc::default();
        let events = Rc::default();
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::clone(&events), Rc::clone(&frames), config);
        let channel = duplex_provider::Provider::<Calculator, _>::new(&transport, channel_options)
            .listen()
            .unwrap();
        let sibling = duplex_provider::Provider::<Tracker, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let readers = selection.check_readers(&transport, &*channel);

        assert!(sibling.metrics().is_none());
        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("ack".into())
        });
        LifecycleDriver::drain_tasks(&clock);
        transport.driver().set_pressure(MAX_BUFFERED_BYTES);
        transport.driver().open_calculator(7);
        assert!(channel.connection().is_none());
        transport.driver().set_pressure(0);
        transport.downgrade().resume_writes();

        let connection = channel.connection().unwrap();
        let weak = transport.downgrade();

        for _ in 0..4096 {
            weak.receive(vec![0]);
        }

        transport.driver().receive_calculator(1, Frame::Ping);
        LifecycleDriver::drain_tasks(&clock);
        transport.driver().receive_calculator(
            1,
            Frame::Close {
                reason: ErrorCode::Timeout.into(),
            },
        );
        assert!(channel.connection().is_none());
        transport.driver().open_calculator(7);
        assert_eq!(channel.connection(), Some(connection));
        LifecycleDriver::drain_tasks(&clock);
        weak.handle_disconnect();
        assert_eq!(sibling.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(sibling.metrics().is_none());
        if let Some(reader) = readers.transport {
            let sample = reader.read();

            assert_eq!(sample.invalid_batches, 4096);
            assert_eq!(sample.capacity_requests, 1);
            assert_eq!(sample.state, duplex_metrics_transport::SampleState::Ended);
        }

        if let Some(reader) = readers.channel {
            let sample = reader.read();

            assert_eq!((sample.sessions_started, sample.sessions_ended), (2, 2));
            assert_eq!(sample.state, duplex_metrics_channel::SampleState::Ended);
        }

        if let Some(mut reader) = readers.log {
            assert_eq!((reader.unread_events(), reader.lost_events()), (7, 0));
            assert!(reader.is_finished());

            let sessions: Vec<_> = reader
                .read(8)
                .into_iter()
                .filter(|event| matches!(event.kind, EventKind::SessionActivated { .. }))
                .map(|event| event.session)
                .collect();

            assert_eq!(sessions, [Some(1), Some(2)]);
        }

        (frames.take(), events.take(), transport.driver().sequence())
    });
}

#[test]
fn should_ignore_late_plain_records_inside_and_after_close() {
    let options = TransportOptions::new()
        .with_metrics()
        .with_logging(duplex_event_log::LogLevel::Information, 16)
        .unwrap();

    for config in [TransportOptions::default(), options] {
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::default(), Rc::default(), config);
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        let weak = transport.downgrade();
        let during = weak.clone();

        channel.subscribe_close(move |_| {
            during.upgrade().unwrap().driver().open_calculator(9);
            during.handle_disconnect_with_reason(ErrorCode::Overload);
        });
        weak.handle_disconnect();
        transport.driver().open_calculator(10);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(transport.driver().sequence(), 1);
        if let Some(reader) = transport.metrics() {
            assert_eq!(reader.read().records_received, 0);
        }
    }
}

#[test]
fn should_ignore_late_protected_handshakes_during_teardown() {
    let client = Transport::prepare_with_security(
        HandshakeDriver::default(),
        Security::new(SecurityRole::Initiator),
        duplex_transport::TransportOptions::default(),
    )
    .start()
    .unwrap();
    let options = TransportOptions::new()
        .with_metrics()
        .with_logging(duplex_event_log::LogLevel::Warning, 1)
        .unwrap();

    for config in [TransportOptions::new(), options] {
        let entropy_calls = Rc::new(std::cell::Cell::new(0));
        let calls = Rc::clone(&entropy_calls);
        let server = Transport::prepare_with_security(
            HandshakeDriver::default(),
            Security::new(SecurityRole::Responder).with_entropy(move |bytes| {
                calls.update(|count| count + 1);
                bytes.fill(1);

                Ok(())
            }),
            config,
        )
        .start()
        .unwrap();
        let initial = entropy_calls.get();
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &server,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let weak = server.downgrade();
        let during = weak.clone();
        let handshake = client.driver().batch();

        channel.subscribe_close(move |_| during.receive(handshake.clone()));
        weak.handle_disconnect();
        weak.receive(client.driver().batch());
        assert_eq!(entropy_calls.get(), initial);
        assert!(server.driver().is_writable());
        if let Some(reader) = server.metrics() {
            let sample = reader.read();

            assert_eq!(sample.records_received, 0);
            assert_eq!(sample.records_completed, None);
            assert_eq!(sample.submission_failures, None);
        }
    }
}

#[test]
fn should_keep_configuration_local_to_the_transport() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    assert!(channel.connection().is_some());
    assert!(transport.metrics().is_none());
    assert!(channel.metrics().is_none());
    assert!(transport.take_log_reader().is_none());
}

#[test]
fn should_reject_recorder_reentry_and_restore_publication_after_unwind() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use crate::support::observation::{ReentrantFactory, ReentrantRecorder};

    let (transport, _) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_observer(ReentrantFactory),
    );
    let recorder = transport
        .observation()
        .unwrap()
        .recorder
        .downcast::<ReentrantRecorder>()
        .unwrap();
    let nested = transport.downgrade();

    recorder
        .on_receive
        .set(Some(Box::new(move || nested.receive(vec![0]))));

    let weak = transport.downgrade();

    assert!(catch_unwind(AssertUnwindSafe(|| weak.receive(vec![0]))).is_err());
    assert_eq!(recorder.received.get(), 1);
    weak.receive(vec![0]);
    assert_eq!(recorder.received.get(), 2);
}
