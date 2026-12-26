use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_event_log::{EventLogExt, EventLogOptions};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_provider::Provider;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::fixtures::tracking_provider::{Notice, Tracker};
use duplex_test_support::frames::Frame;
use duplex_transport::{Submission, TransportOptions};

use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};

#[test]
fn should_observe_installation_before_disconnect_inside_ack_submission() {
    let options = TransportOptions::new()
        .with_metrics()
        .with_logging(duplex_event_log::LogLevel::Information, 16)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let config = ChannelOptions::without_health_checks();
    let provider = Provider::<Calculator, _>::new(&transport, config.clone().with_metrics());

    provider.subscribe_ack(|_| panic!("the connection has already ended"));

    let channel = provider.listen().unwrap();
    let sibling = Provider::<Tracker, _>::new(&transport, config)
        .listen()
        .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_tracking(1);
    LifecycleDriver::drain_tasks(&clock);
    // The Ack crosses the batch threshold, so submission runs inside the install call.
    sibling
        .send(&Notice {
            text: "x".repeat(65_520).into(),
        })
        .unwrap();

    let reader = channel.metrics().unwrap();

    driver.set_submit_hook(move |driver, slices| {
        assert!(
            slices
                .iter()
                .flat_map(|slice| &slice.frames)
                .any(|frame| matches!(frame, Frame::Ack { id: 7, .. }))
        );
        assert_eq!(reader.read().sessions_started, 1);
        driver.transport().handle_disconnect();

        Submission::Complete
    });
    driver.open_calculator(7);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
    LifecycleDriver::drain_tasks(&clock);
    {
        let last = channel.metrics().unwrap().read();

        assert_eq!((last.sessions_started, last.sessions_ended), (1, 1));
        assert_eq!(last.state, duplex_metrics_channel::SampleState::Ended);

        let records = transport.metrics().unwrap().read();

        assert_eq!(
            records.records_completed,
            Some(records.records_submitted - 1)
        );
        assert_eq!(records.submission_failures, Some(0));
    }

    {
        use duplex_core::Protocol;
        use duplex_test_support::fixtures::calculator_provider::Calculation;
        use duplex_transport::EventKind;

        let events = transport.take_log_reader().unwrap().read(16);

        assert!(matches!(
            events.last().unwrap().kind,
            EventKind::TransportEnded(_)
        ));

        let local: Vec<_> = events
            .iter()
            .filter(|event| event.channel == Some(Calculation::CHANNEL_ID))
            .collect();

        assert_eq!(local.len(), 3);
        assert!(local.iter().all(|event| event.session == Some(1)));
        assert!(matches!(local[0].kind, EventKind::SessionActivated { .. }));
        assert_eq!(
            local[1].kind,
            EventKind::SessionEnded(ErrorCode::ConnectionLoss)
        );
        assert_eq!(
            local[2].kind,
            EventKind::ChannelClosed(ErrorCode::ConnectionLoss)
        );
    }
}

#[test]
fn should_not_install_a_prepared_ack_after_close_or_count_late_capacity_signals() {
    let options = TransportOptions::new()
        .with_metrics()
        .with_logging(duplex_event_log::LogLevel::Information, 8)
        .unwrap();
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options);
    let channel = Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let driver = transport.driver();

    driver.set_random_hook(|driver| {
        driver.set_pressure(MAX_BUFFERED_BYTES);

        [0; 16]
    });
    driver.open_calculator(7);

    let weak = transport.downgrade();

    weak.handle_disconnect();
    driver.set_pressure(0);
    weak.resume_writes();
    weak.complete_write(driver.sequence());
    weak.fail_write(driver.sequence(), duplex_transport::FailureCategory::Flush);
    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(driver.random_calls(), 1);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(transport.end_details().unwrap().failure, None);
    {
        let last = channel.metrics().unwrap().read();

        assert_eq!((last.sessions_started, last.sessions_ended), (0, 0));
        assert_eq!(
            last.gauges.unwrap().opening_state,
            Ok(duplex_transport::OpeningState::PreparedAck)
        );

        let last = transport.metrics().unwrap().read();

        assert_eq!(last.records_received, 1);
        assert_eq!(last.records_submitted, 1);
        assert_eq!(last.records_completed, Some(1));
        assert_eq!(last.capacity_requests, 1);
    }

    {
        use duplex_transport::EventKind;

        let events = transport.take_log_reader().unwrap().read(8);

        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0].kind,
            EventKind::ChannelClosed(ErrorCode::ConnectionLoss)
        );
        assert_eq!(
            events[0].phase,
            Some(duplex_transport::OpeningState::PreparedAck)
        );
        assert!(matches!(events[1].kind, EventKind::TransportEnded(_)));
    }
}
