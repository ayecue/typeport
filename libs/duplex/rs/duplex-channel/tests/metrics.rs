use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Message, Role};
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{SampleState, TransportMetricsExt, TransportMetricsOptions};
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, Log};
use duplex_test_support::fixtures::tracking_provider::Tracker;
use duplex_test_support::frames::{Frame, Key, Slice};
use duplex_transport::{FailureCategory, OpeningState, Submission, TransportOptions};

use crate::support::CalculatorFixture;
use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};

#[test]
fn should_report_busy_only_for_exchange_gauges_during_waker_replacement() {
    use std::cell::Cell;
    use std::pin::pin;
    use std::task::{Context, Waker};

    use duplex_transport::Busy;

    use crate::support::observation::SamplingWaker;

    let (transport, _) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .connect()
    .unwrap();
    let reader = user.metrics().unwrap();
    let mut response = pin!(user.send(&Add { a: 1, b: 2 }).unwrap());
    let before = reader.read_detailed();

    assert_eq!(before.gauges.unwrap().outbound_requests, Ok(1));

    let samples = Rc::new(Cell::new(None));
    let waker = SamplingWaker::create({
        let samples = Rc::clone(&samples);
        let reader = reader.clone();

        move || samples.set(Some([reader.read(), reader.read_detailed()]))
    });

    assert!(
        response
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    drop(waker);
    assert!(samples.get().is_none());
    assert!(
        response
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );

    let [normal, detailed] = samples.take().unwrap();

    for (sample, credit) in [(normal, None), (detailed, Some(Err(Busy)))] {
        let gauges = sample.gauges.unwrap();

        assert_eq!(gauges.opening_state, Ok(OpeningState::Opening));
        assert_eq!(gauges.preconnection_messages, Err(Busy));
        assert_eq!(gauges.outbound_requests, Err(Busy));
        assert_eq!(gauges.inbound_requests, Err(Busy));
        assert_eq!(gauges.waiting_for_credit, credit);
    }

    assert_eq!(reader.read_detailed(), before);
}

#[test]
fn should_balance_record_bytes_and_exchange_counts_on_independent_memory_peers() {
    use std::cell::RefCell;

    use duplex_test_support::ManualScheduler;
    use duplex_test_support::fixtures::calculator_provider;
    use duplex_test_support::future::Executor;

    use crate::support::local::Local;

    let options = TransportOptions::new().with_metrics();
    let clock = ManualScheduler::default();
    let (near, far) = Local::create_pair_with_options(clock.clone(), options.clone(), options);
    let config = ChannelOptions::without_health_checks().with_metrics();
    let user = duplex_client::Client::<User, _>::new(&near, config.clone())
        .connect()
        .unwrap();
    let setup = duplex_provider::Provider::<Calculator, _>::new(&far, config);
    let slot = Rc::new(RefCell::new(None));

    setup.handle::<calculator_provider::Add>({
        let slot = Rc::clone(&slot);

        move |_, responder, _| assert!(slot.replace(Some(responder)).is_none())
    });

    let provider = setup.listen().unwrap();
    let client = user.metrics().unwrap();
    let service = provider.metrics().unwrap();
    let response = user.send(&Add { a: 2, b: 3 }).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(client.read().gauges.unwrap().outbound_requests, Ok(1));
    assert_eq!(service.read().gauges.unwrap().inbound_requests, Ok(1));
    slot.take().unwrap().respond(5);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(Executor::poll_ready_output(response), Ok(5));
    assert_eq!(client.read().gauges.unwrap().outbound_requests, Ok(0));
    assert_eq!(service.read().gauges.unwrap().inbound_requests, Ok(0));

    let near = near.metrics().unwrap().read();
    let far = far.metrics().unwrap().read();

    for (sender, receiver) in [(near, far), (far, near)] {
        assert!(sender.records_submitted > 0);
        assert_eq!(sender.records_submitted, receiver.records_received);
        assert_eq!(sender.bytes_submitted, receiver.bytes_received);
        assert_eq!(sender.records_completed, Some(sender.records_submitted));
        assert_eq!(sender.submission_failures, Some(0));

        let gauges = sender.gauges.unwrap();

        assert_eq!(gauges.attached_channels, Ok(1));
        assert_eq!(gauges.ready_dispatch, Ok(0));
        assert_eq!(gauges.ordered_bytes, Ok(0));
        assert_eq!(gauges.reserved_bytes, 0);
    }
}

#[test]
fn should_disconnect_without_a_write_failure_when_a_memory_peer_drops_before_delivery() {
    use duplex_test_support::ManualScheduler;

    use crate::support::local::Local;

    let options = TransportOptions::new().with_metrics();
    let clock = ManualScheduler::default();
    let (near, far) = Local::create_pair_with_options(clock.clone(), options.clone(), options);
    let _user =
        duplex_client::Client::<User, _>::new(&near, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let reader = near.metrics().unwrap();

    while reader.read().records_submitted == 0 {
        assert!(clock.run_task());
    }

    drop(far);
    LifecycleDriver::drain_tasks(&clock);

    let sample = reader.read();
    let end = sample.end_details.unwrap();

    assert_eq!(end.reason, ErrorCode::ConnectionLoss);
    assert_eq!(end.failure, None);
    assert_eq!(sample.records_submitted, 1);
    assert_eq!(sample.records_completed, Some(0));
    assert_eq!(sample.submission_failures, Some(0));
}

#[test]
fn should_count_nested_relay_pauses_once() {
    let (transport, _) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let reader = transport.metrics().unwrap();
    let mut ports = Vec::new();
    let calculator = duplex_relay::Relay::spawn::<Calculator>(&transport, |port| ports.push(port));
    let tracker = duplex_relay::Relay::spawn::<Tracker>(&transport, |port| ports.push(port));

    transport.driver().open_calculator(7);
    transport.driver().open_tracking(7);
    assert_eq!(reader.read().read_pauses, 1);
    drop(calculator);
    assert!(reader.read().gauges.unwrap().reads_paused);
    drop(tracker);
    assert!(!reader.read().gauges.unwrap().reads_paused);
}

#[test]
fn should_distinguish_waiting_for_credit_from_waiting_for_capacity() {
    use std::pin::pin;

    use duplex_core::Protocol;
    use duplex_test_support::fixtures::calculator_client::Sum;
    use duplex_test_support::fixtures::calculator_provider::Calculation;
    use duplex_test_support::future::Executor;

    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), TransportOptions::new());
    let user = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .connect()
    .unwrap();
    let reader = user.metrics().unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (mut writer, _reply) = user.send(&Sum {}).unwrap();

    Executor::poll_ready_output(writer.send(&1)).unwrap();

    let mut second = pin!(writer.send(&2));

    assert!(Executor::poll(&mut second).is_pending());
    assert_eq!(reader.read().gauges.unwrap().waiting_for_credit, None);
    assert_eq!(
        reader.read_detailed().gauges.unwrap().waiting_for_credit,
        Some(Ok(1))
    );
    driver.set_pressure(MAX_BUFFERED_BYTES);
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![Frame::MessageCredit { id: 0, count: 1 }],
    );
    assert!(Executor::poll(&mut second).is_pending());
    assert_eq!(
        reader.read_detailed().gauges.unwrap().waiting_for_credit,
        Some(Ok(0))
    );
    assert_eq!(reader.read().overload_returns, 0);
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    Executor::poll_ready_output(second).unwrap();
}

#[test]
fn should_count_only_attributed_submission_failures() {
    for (rejection, failure) in [
        (Some(ErrorCode::Overload), None),
        (Some(ErrorCode::Busy), None),
        (Some(ErrorCode::ConnectionLoss), None),
        (None, None),
        (None, Some(FailureCategory::Read)),
        (None, Some(FailureCategory::Flush)),
        (None, Some(FailureCategory::Write)),
    ] {
        let (transport, clock) = LifecycleDriver::create_with_options(
            Rc::default(),
            Rc::default(),
            TransportOptions::new().with_metrics(),
        );

        transport
            .driver()
            .set_submit_hook(move |_, _| rejection.map_or(Submission::Pending, Submission::Failed));

        let _provider = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        let weak = transport.downgrade();

        if let Some(category) = failure {
            weak.fail_write(1, category);
        }

        weak.handle_disconnect();
        weak.fail_write(1, FailureCategory::Write);
        weak.complete_write(1);

        let sample = transport.metrics().unwrap().read();

        assert_eq!(sample.records_submitted, 1);
        assert_eq!(sample.records_completed, Some(0));
        assert_eq!(
            sample.submission_failures,
            Some(u64::from(failure == Some(FailureCategory::Write)))
        );

        let end = sample.end_details.unwrap();

        assert_eq!(end.reason, rejection.unwrap_or(ErrorCode::ConnectionLoss));
        assert_eq!(end.failure, failure);
    }
}

#[test]
fn should_observe_prepared_ack_without_repeating_the_handshake() {
    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let provider = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let reader = provider.metrics().unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().set_random_hook(|driver| {
        driver.set_pressure(MAX_BUFFERED_BYTES);

        [0; 16]
    });
    transport.driver().open_calculator(7);
    transport.driver().open_calculator(7);
    assert_eq!(
        reader.read().gauges.unwrap().opening_state,
        Ok(OpeningState::PreparedAck)
    );
    assert_eq!(reader.read().sessions_started, 0);
    assert!(
        transport
            .metrics()
            .unwrap()
            .read()
            .gauges
            .unwrap()
            .waiting_for_capacity
    );
    transport.driver().set_pressure(0);
    transport.downgrade().resume_writes();
    assert_eq!(reader.read().sessions_started, 1);
    assert_eq!(transport.driver().random_calls(), 1);
}

#[test]
fn should_distinguish_local_overload_closure_from_a_remote_reason() {
    let (transport, _) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), TransportOptions::new());
    let provider = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let user = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .connect()
    .unwrap();

    provider.close(ErrorCode::Overload);
    provider.close(ErrorCode::Overload);
    transport
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::Overload);
    assert_eq!(provider.metrics().unwrap().read().overload_closes, 1);
    assert_eq!(user.metrics().unwrap().read().overload_closes, 0);
}

#[test]
fn should_count_attempts_before_synchronous_input_and_only_matching_completions() {
    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let reader = transport.metrics().unwrap();

    transport.driver().set_submit_hook({
        let reader = reader.clone();

        move |driver, _| {
            assert_eq!(reader.read().records_submitted, driver.sequence());
            if driver.sequence() == 1 {
                driver.open_calculator(7);
            }

            Submission::Pending
        }
    });

    let _channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let weak = transport.downgrade();

    weak.resume_writes();
    assert!(reader.read().gauges.unwrap().submission_pending);
    weak.complete_write(1);
    weak.complete_write(1);
    weak.fail_write(1, FailureCategory::Write);
    assert_eq!(reader.read().records_completed, Some(1));
    weak.fail_write(2, FailureCategory::Flush);
    weak.complete_write(2);
    weak.handle_disconnect();

    let sample = reader.read();

    assert_eq!(sample.records_received, 1);
    assert_eq!(sample.records_submitted, 2);
    assert_eq!(sample.records_completed, Some(1));
    assert_eq!(sample.submission_failures, Some(0));
    assert!(sample.bytes_submitted > 0 && sample.bytes_received > 0);
    assert_eq!(
        sample.end_details.unwrap().failure,
        Some(FailureCategory::Flush)
    );
}

#[test]
fn should_preserve_precleanup_gauges_on_unwind_and_release_owners() {
    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let reader = transport.metrics().unwrap();
    let weak = transport.downgrade();

    transport.driver().set_writable(false);

    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let local = channel.metrics().unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let before = reader.read().gauges.unwrap();

    assert!(before.ordered_bytes.unwrap() > 0);
    channel.subscribe_close({
        let reader = reader.clone();
        let local = local.clone();

        move |_| {
            assert_eq!(reader.read().state, SampleState::Ending);
            assert_eq!(
                local.read().state,
                duplex_metrics_channel::SampleState::Ending
            );
            panic!("test callback");
        }
    });
    assert!(catch_unwind(AssertUnwindSafe(|| weak.handle_disconnect())).is_err());
    drop(channel);
    drop(transport);
    assert!(weak.upgrade().is_none());
    assert_eq!(
        local.read().state,
        duplex_metrics_channel::SampleState::Ended
    );
    assert_eq!(reader.read().state, SampleState::Ended);
    assert_eq!(reader.read().gauges, Some(before));
}

#[test]
fn should_preserve_detached_counts_without_inventing_a_reason() {
    let (transport, _) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let reader = transport.metrics().unwrap();

    transport.downgrade().receive(vec![0]);
    drop(transport);

    let sample = reader.read();

    assert_eq!(sample.state, SampleState::Detached);
    assert_eq!(sample.end_details, None);
    assert_eq!(sample.invalid_batches, 1);
    assert_eq!(sample.gauges, None);
}

#[test]
fn should_distinguish_partial_batches_frame_errors_and_notification_errors() {
    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let reader = transport.metrics().unwrap();

    transport.driver().open_calculator(7);
    channel.subscribe::<Log>(|_, _| panic!("invalid notification dispatched"));

    let valid = CalculatorFixture::create_batch(Role::Client, 1, vec![Frame::Ping]);
    let mut batch = Slice::encode_slices(
        1,
        &[
            (Key::Route, valid.clone()),
            (Key::Alias(99), valid.clone()),
            (Key::Route, valid.clone()),
        ],
    );

    batch.truncate(batch.len() - 5);
    transport.downgrade().receive(batch);

    let mut frame = valid.encode();

    *frame.last_mut().unwrap() = 0;
    transport.downgrade().receive(frame);
    transport.driver().receive_calculator(
        1,
        Frame::Message {
            type_id: Log::ID,
            id: None,
            body: vec![255],
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    let sample = reader.read();

    assert_eq!(sample.invalid_batches, 1);
    assert_eq!(sample.unrouted_slices, 1);
    assert_eq!(sample.malformed_slices, 1);
    assert_eq!(channel.metrics().unwrap().read().invalid_notifications, 1);
}

#[test]
fn should_sample_two_protocols_across_relisten_and_drop_close() {
    let (transport, clock) =
        LifecycleDriver::create_with_options(Rc::default(), Rc::default(), TransportOptions::new());
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let other = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .listen()
    .unwrap();
    let readers = [channel.metrics().unwrap(), other.metrics().unwrap()];
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(7);
    driver.open_calculator(7);
    driver.receive_calculator(
        1,
        Frame::Close {
            reason: ErrorCode::Timeout.into(),
        },
    );
    assert_eq!(
        readers[0].read().gauges.unwrap().opening_state,
        Ok(OpeningState::Listening)
    );
    driver.open_calculator(7);
    drop(channel);
    drop(other);
    assert_eq!(readers[0].read().sessions_started, 2);
    assert_eq!(readers[0].read().sessions_ended, 2);
    assert_eq!(readers[1].read().sessions_started, 0);
    assert!(
        readers
            .iter()
            .all(|reader| reader.read().state == duplex_metrics_channel::SampleState::Ended)
    );
}

#[test]
fn should_sample_capacity_without_querying_the_driver_or_counting_waits_as_overloads() {
    let (transport, clock) = LifecycleDriver::create_with_options(
        Rc::default(),
        Rc::default(),
        TransportOptions::new().with_metrics(),
    );
    let reader = transport.metrics().unwrap();

    assert_eq!(reader.read().driver_bytes_last_observed, None);
    transport.driver().set_pressure(MAX_BUFFERED_BYTES);

    let mut options = ChannelOptions::without_health_checks().with_metrics();

    options.limits.queued_items = 1;

    let user = duplex_client::Client::<User, _>::new(&transport, options.clone())
        .connect()
        .unwrap();
    let _provider = duplex_provider::Provider::<Calculator, _>::new(&transport, options)
        .listen()
        .unwrap();

    transport.driver().on_capacity({
        let reader = reader.clone();

        move || assert_eq!(reader.read().driver_bytes_last_observed, None)
    });
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(reader.read().capacity_requests, 1);
    assert_eq!(
        reader.read().driver_bytes_last_observed,
        Some(MAX_BUFFERED_BYTES)
    );

    let request = Add { a: 1, b: 2 };
    let _first = user.send(&request).unwrap();

    assert!(user.send(&request).is_err());

    let local = user.metrics().unwrap().read_detailed();

    assert_eq!(local.overload_returns, 1);
    assert_eq!(local.gauges.unwrap().preconnection_messages, Ok(1));
    assert_eq!(local.gauges.unwrap().outbound_requests, Ok(1));
}

#[test]
fn should_hide_the_observed_driver_bytes_only_when_detached() {
    for ended in [false, true] {
        let (transport, clock) = LifecycleDriver::create_with_options(
            Rc::default(),
            Rc::default(),
            TransportOptions::new().with_metrics(),
        );
        let reader = transport.metrics().unwrap();

        transport.driver().set_pressure(MAX_BUFFERED_BYTES);

        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(
            reader.read().driver_bytes_last_observed,
            Some(MAX_BUFFERED_BYTES)
        );
        if ended {
            transport.downgrade().handle_disconnect();
        }

        drop(channel);
        drop(transport);

        let sample = reader.read();

        assert_eq!(
            sample.state,
            if ended {
                SampleState::Ended
            } else {
                SampleState::Detached
            }
        );
        assert_eq!(sample.gauges.is_some(), ended);
        assert_eq!(
            sample.driver_bytes_last_observed,
            ended.then_some(MAX_BUFFERED_BYTES)
        );
    }
}

#[test]
fn should_capture_published_health_before_reentrant_disconnect_with_only_channel_metrics() {
    use duplex_channel::Health;
    use duplex_core::{HealthCheck, HealthCheckSetting};

    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let config = ChannelOptions {
        health_check: Some(HealthCheckSetting::On(HealthCheck {
            unhealthy_threshold: 0,
            close_threshold: 8,
            ..HealthCheck::DEFAULT
        })),
        ..ChannelOptions::default()
    }
    .with_metrics();
    let channel = duplex_provider::Provider::<Calculator, _>::new(&transport, config)
        .listen()
        .unwrap();
    let sibling =
        duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    assert!(sibling.metrics().is_none());
    assert!(transport.metrics().is_none());

    let reader = channel.metrics().unwrap();
    let weak = transport.downgrade();

    channel.subscribe_health({
        let reader = reader.clone();

        move |health| {
            assert_eq!(health, Health::Unhealthy);
            assert_eq!(reader.read().gauges.unwrap().health, health);
            weak.handle_disconnect();
        }
    });
    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    channel.check();
    channel.check();

    let sample = reader.read();

    assert_eq!(sample.state, duplex_metrics_channel::SampleState::Ended);
    assert_eq!(sample.gauges.unwrap().health, Health::Unhealthy);
}
