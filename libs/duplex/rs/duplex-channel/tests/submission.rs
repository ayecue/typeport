use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Role};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_relay::RelayError;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::future::Executor;
use duplex_transport::{
    Driver, Error, FailureCategory, Submission, Transport, TransportEnd, TransportOptions,
};

use crate::support::lifecycle::{CallbackWaker, LifecycleDriver};
use crate::support::security::{HandshakeDriver, SecurityFixture};
use crate::support::submission::Initiator;
use crate::support::teardown::TeardownFixture;

#[test]
fn should_reject_drain_and_relay_after_an_untracked_handoff() {
    let transport = Transport::prepare(
        HandshakeDriver::default(),
        duplex_transport::TransportOptions::default(),
    )
    .start()
    .unwrap();
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(transport.driver().scheduler());
    assert!(!transport.driver().is_writable());
    assert_eq!(channel.close_reason(), None);
    assert_eq!(
        Executor::poll(&mut pin!(transport.drain())),
        Poll::Ready(Err(Error::Rejection(ErrorCode::UnhandledMessage)))
    );
    assert_eq!(
        Executor::poll(&mut pin!(channel.drain())),
        Poll::Ready(Err(Error::Rejection(ErrorCode::UnhandledMessage)))
    );
    assert!(matches!(
        duplex_relay::Relay::try_spawn_channel(&transport, 1, Role::Provider, |_| unreachable!()),
        Err(RelayError::UntrackedDriver)
    ));
}

#[test]
fn should_reject_an_untracked_outcome_from_a_tracked_driver() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());

    transport
        .driver()
        .set_submit_hook(|_, _| Submission::Untracked);

    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_serialize_synchronous_security_handshake_records() {
    let client = Initiator::connect(false);

    assert_eq!(client.driver().sequence.get(), 2);
    assert_eq!(
        Executor::poll(&mut pin!(client.drain())),
        Poll::Ready(Ok(()))
    );
}

#[test]
fn should_wait_for_each_pending_security_handshake_record() {
    let client = Initiator::connect(true);

    assert_eq!(client.driver().sequence.get(), 1);
    client.downgrade().complete_write(1);
    assert_eq!(client.driver().sequence.get(), 2);

    let mut drain = pin!(client.drain());

    client.downgrade().complete_write(1);
    assert!(Executor::poll(&mut drain).is_pending());
    client.downgrade().complete_write(2);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_serialize_a_synchronous_reply() {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(events.clone(), Rc::default());

    transport.driver().set_submit_hook(|driver, _| {
        if driver.sequence() == 1 {
            driver.open_calculator(7);
            driver.transport().resume_writes();
        }

        Submission::Pending
    });

    let _channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(*events.borrow(), ["Listen"]);
    transport.downgrade().complete_write(1);
    assert_eq!(*events.borrow(), ["Listen", "Ack:7:1"]);
}

#[test]
fn should_preserve_a_disconnect_during_submission() {
    for result in [
        Submission::Complete,
        Submission::Pending,
        Submission::Failure(ErrorCode::Overload),
    ] {
        let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
        let mut result = Some(result);

        transport.driver().set_submit_hook(move |driver, _| {
            driver
                .transport()
                .handle_disconnect_with_reason(ErrorCode::Denial);

            result.take().unwrap()
        });

        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.close_reason(), Some(ErrorCode::Denial));
        assert_eq!(
            Executor::poll(&mut pin!(transport.drain())),
            Poll::Ready(Err(Error::ChannelEnd(ErrorCode::Denial)))
        );
    }
}

#[test]
fn should_preserve_the_first_failure_reported_inside_submit() {
    let options = TransportOptions::new();
    let options = options.with_metrics();

    for first in [FailureCategory::Read, FailureCategory::Write] {
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::default(), Rc::default(), options.clone());

        transport.driver().set_submit_hook(move |driver, _| {
            let weak = driver.transport();

            weak.fail_write(driver.sequence() - 1, FailureCategory::Write);
            if first == FailureCategory::Read {
                weak.handle_failure(ErrorCode::Denial, first);
            }

            weak.fail_write(driver.sequence(), FailureCategory::Write);

            Submission::Failure(ErrorCode::Overload)
        });

        let _channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);

        let end = transport.end_details().unwrap();
        let reason = if first == FailureCategory::Read {
            ErrorCode::Denial
        } else {
            ErrorCode::ConnectionLoss
        };

        assert_eq!(end.reason, reason);
        assert_eq!(end.failure, Some(first));

        {
            let sample = transport.metrics().unwrap().read();

            assert_eq!(sample.records_submitted, 1);
            assert_eq!(sample.records_completed, Some(0));
            assert_eq!(
                sample.submission_failures,
                Some(u64::from(first == FailureCategory::Write))
            );
        }
    }
}

#[test]
fn should_preserve_the_end_reported_before_submission_panics() {
    for (reason, failure) in [
        (ErrorCode::Denial, None),
        (ErrorCode::Denial, Some(FailureCategory::Read)),
        (ErrorCode::ConnectionLoss, Some(FailureCategory::Write)),
    ] {
        let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());

        transport.driver().set_submit_hook(move |driver, _| {
            let weak = driver.transport();

            match failure {
                Some(FailureCategory::Write) => {
                    weak.fail_write(driver.sequence(), FailureCategory::Write);
                }
                Some(failure) => weak.handle_failure(reason, failure),
                None => weak.handle_disconnect_with_reason(reason),
            }

            panic!("submit");
        });

        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let payload = TeardownFixture::catch(|| LifecycleDriver::drain_tasks(&clock));

        TeardownFixture::assert_message(&*payload, "submit");
        assert_eq!(
            transport.end_details(),
            Some(TransportEnd { reason, failure })
        );
        assert_eq!(channel.close_reason(), Some(reason));
        assert_eq!(transport.driver().end_calls(), 1);
    }
}

#[test]
fn should_end_the_transport_when_a_handshake_submission_panics() {
    let client = Initiator::connect(true);

    client.driver().panic_sequence.set(Some(2));

    let payload = TeardownFixture::catch(|| client.downgrade().complete_write(1));

    TeardownFixture::assert_message(&*payload, "handshake");
    assert_eq!(client.end_reason(), Some(ErrorCode::ConnectionLoss));
    client.downgrade().resume_writes();
    assert_eq!(client.driver().sequence.get(), 2);
    assert_eq!(
        Executor::poll(&mut pin!(client.drain())),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
}

#[test]
fn should_submit_the_next_handshake_record_after_a_drain_waker_panics() {
    let client = Initiator::connect(true);
    let mut drain = pin!(client.drain());
    let waker = CallbackWaker::create(|| panic!("drain waker"));

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let payload = TeardownFixture::catch(|| client.downgrade().complete_write(1));

    TeardownFixture::assert_message(&*payload, "drain waker");
    assert_eq!(client.driver().sequence.get(), 2);
    client.downgrade().complete_write(2);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_submit_channel_output_after_the_handshake_reply_wakes_a_panicking_drain() {
    let (near, far, queue) = SecurityFixture::create_authenticated_transports();
    let (user, _calculator, queue) = SecurityFixture::create_calculator((near.clone(), far, queue));

    let mut drain = pin!(near.drain());
    let waker = CallbackWaker::create(|| panic!("drain waker"));

    queue.run_tasks();
    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let payload = TeardownFixture::catch(|| {
        queue.deliver();
    });

    TeardownFixture::assert_message(&*payload, "drain waker");
    // Two handshake records precede the Open.
    assert_eq!(near.driver().sequence(), 3);
    queue.deliver();
    assert!(user.connection().is_some());
}

#[test]
fn should_disconnect_on_premature_completion() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());

    transport.driver().set_submit_hook(|driver, _| {
        driver.transport().complete_write(driver.sequence());

        Submission::Pending
    });

    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_ignore_a_duplicate_completion_while_the_next_record_is_pending() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());

    transport.driver().set_submit_hook(|driver, _| {
        driver.transport().complete_write(driver.sequence() - 1);

        Submission::Pending
    });

    let _channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    transport.driver().open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);

    let first = transport.driver().sequence();

    transport.downgrade().complete_write(first);

    let second = transport.driver().sequence();

    assert_ne!(first, second);

    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    transport.downgrade().resume_writes();
    assert!(Executor::poll(&mut drain).is_pending());
    transport.downgrade().complete_write(first);
    assert!(Executor::poll(&mut drain).is_pending());
    transport.downgrade().complete_write(second);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}
