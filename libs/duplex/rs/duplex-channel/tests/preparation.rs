use std::cell::Cell;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_core::ErrorCode;
use duplex_provider::Provider;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_transport::{
    Driver, EntropyUnavailable, Error, FailureCategory, Security, SecurityRole, StartError,
    Transport, TransportOptions,
};

use crate::support::lifecycle::{CallbackWaker, LifecycleDriver};
use crate::support::preparation::StartupDriver;
use crate::support::submission::Initiator;

#[test]
fn should_defer_handshakes_until_start() {
    let owner = Transport::prepare(StartupDriver::default(), TransportOptions::default());
    let _user = Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let driver = owner.transport().driver();

    driver.run_tasks();
    assert_eq!(driver.starts.get(), 0);
    assert!(driver.frames.borrow().is_empty());

    let transport = owner.start().unwrap();

    transport.driver().run_tasks();
    assert!(matches!(
        &transport.driver().frames.borrow()[..],
        [Frame::Open { .. }]
    ));
}

#[test]
fn should_accept_synchronous_input_before_listen() {
    let driver = StartupDriver::new(|receiver| {
        StartupDriver::open(&receiver);

        Ok(())
    });
    let owner = Transport::prepare(driver, TransportOptions::default());
    let provider =
        Provider::<Calculator, _>::new(owner.transport(), ChannelOptions::without_health_checks())
            .listen()
            .unwrap();

    StartupDriver::open(&owner.transport().downgrade());
    assert!(provider.connection().is_none());

    let transport = owner.start().unwrap();

    transport.driver().run_tasks();
    assert!(provider.connection().is_some());
    assert!(matches!(
        &transport.driver().frames.borrow()[..],
        [Frame::Ack { id: 7, .. }]
    ));
}

#[test]
fn should_revoke_prepared_attachments_on_drop() {
    let owner = Transport::prepare(StartupDriver::default(), TransportOptions::default());
    let transport = owner.transport().clone();
    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());

    let channel = Client::<User, _>::new(&transport, ChannelOptions::default())
        .connect()
        .unwrap();

    drop(owner);
    assert_eq!(
        Executor::poll(&mut drain),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ClosedChannel)))
    );
    assert_eq!(channel.close_reason(), Some(ErrorCode::ClosedChannel));
    assert_eq!(transport.driver().starts.get(), 0);
    assert_eq!(transport.driver().ends.get(), 1);
    assert!(transport.driver().frames.borrow().is_empty());
}

#[test]
fn should_preserve_synchronous_disconnect_on_start_failure() {
    let driver = StartupDriver::new(|receiver| {
        receiver.handle_disconnect_with_reason(ErrorCode::Timeout);

        Err(StartError(ErrorCode::ConnectionLoss))
    });
    let owner = Transport::prepare(driver, TransportOptions::default());
    let transport = owner.transport().clone();
    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());

    let channel = Client::<User, _>::new(&transport, ChannelOptions::default())
        .connect()
        .unwrap();

    assert_eq!(owner.start().err(), Some(StartError(ErrorCode::Timeout)));
    assert_eq!(
        Executor::poll(&mut drain),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::Timeout)))
    );
    assert_eq!(channel.close_reason(), Some(ErrorCode::Timeout));
    assert_eq!(transport.driver().ends.get(), 1);
    assert!(transport.driver().frames.borrow().is_empty());
}

#[test]
fn should_abort_partial_start_on_panic() {
    let driver = StartupDriver::new(|_| panic!("start"));
    let owner = Transport::prepare(driver, TransportOptions::default());
    let transport = owner.transport().clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| owner.start()));

    assert!(result.is_err());
    assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
    assert_eq!(transport.driver().ends.get(), 1);
}

#[test]
fn should_wake_drain_on_start_without_endpoints() {
    let owner = Transport::prepare(StartupDriver::default(), TransportOptions::default());
    let transport = owner.transport().clone();
    let mut drain = pin!(transport.drain());
    let woke = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&woke);
    let waker = CallbackWaker::create(move || signal.store(true, Ordering::Relaxed));

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    owner.start().unwrap();
    assert!(woke.load(Ordering::Relaxed));
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_wait_for_open_after_start_under_pressure() {
    let driver = StartupDriver::new(|receiver| {
        let transport = receiver.upgrade().unwrap();

        assert!(Executor::poll(&mut pin!(transport.drain())).is_pending());

        Ok(())
    });

    driver.blocked.set(true);

    let owner = Transport::prepare(driver, TransportOptions::default());
    let transport = owner.transport().clone();
    let _user = Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    owner.start().unwrap();
    transport.driver().run_tasks();
    assert!(transport.driver().frames.borrow().is_empty());
    assert!(Executor::poll(&mut drain).is_pending());
    transport.driver().blocked.set(false);
    transport.downgrade().resume_writes();
    assert!(matches!(
        &transport.driver().frames.borrow()[..],
        [Frame::Open { .. }]
    ));
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_wait_for_security_completion_without_endpoints() {
    let transport = Initiator::connect(true);
    let driver = transport.driver();
    let receiver = transport.downgrade();
    let mut drain = pin!(transport.drain());

    assert_eq!(driver.sequence.get(), 1);
    assert!(Executor::poll(&mut drain).is_pending());
    driver.blocked.set(true);
    receiver.complete_write(1);
    assert_eq!(driver.sequence.get(), 1);
    assert!(Executor::poll(&mut drain).is_pending());
    driver.blocked.set(false);
    receiver.resume_writes();
    assert_eq!(driver.sequence.get(), 2);
    assert!(Executor::poll(&mut drain).is_pending());
    receiver.complete_write(2);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_report_write_failure_after_delayed_handshake() {
    let transport = Initiator::connect(true);
    let receiver = transport.downgrade();

    transport.driver().blocked.set(true);
    receiver.complete_write(1);

    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    transport.driver().blocked.set(false);
    receiver.resume_writes();
    receiver.fail_write(2, FailureCategory::Write);
    assert_eq!(
        Executor::poll(&mut drain),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
}

#[test]
fn should_drain_open_after_synchronous_security_replies() {
    thread_local! {
        static CLIENT: Cell<Option<Transport<Initiator>>> = const { Cell::new(None) };
    }

    let driver = Initiator::new(false);

    driver.blocked.set(true);

    let owner = Transport::prepare_with_security(
        driver,
        Security::new(SecurityRole::Initiator),
        TransportOptions::default(),
    );
    let transport = owner.transport().clone();
    let _user = Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    owner.start().unwrap();
    assert_eq!(transport.driver().sequence.get(), 0);
    CLIENT.set(Some(transport.clone()));

    let waker = CallbackWaker::create(|| {
        let client = CLIENT.take().unwrap();

        assert_eq!(client.driver().sequence.get(), 1);
        assert!(Executor::poll(&mut pin!(client.drain())).is_pending());
        assert_eq!(client.driver().sequence.get(), 1);
    });

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    transport.driver().blocked.set(false);
    transport.downgrade().resume_writes();
    assert!(CLIENT.take().is_none());
    assert_eq!(transport.driver().sequence.get(), 3);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_wait_for_deferred_open_after_immediate_security_start() {
    let transport = Initiator::connect(false);
    let _user = Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let mut drain = pin!(transport.drain());

    assert_eq!(transport.driver().sequence.get(), 2);
    assert!(Executor::poll(&mut drain).is_pending());
    LifecycleDriver::drain_tasks(transport.driver().scheduler());
    assert_eq!(transport.driver().sequence.get(), 3);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_fail_prepared_drain_on_security_setup_error() {
    let owner = Transport::prepare_with_security(
        StartupDriver::default(),
        Security::new(SecurityRole::Initiator).with_entropy(|_| Err(EntropyUnavailable)),
        TransportOptions::default(),
    );
    let transport = owner.transport().clone();
    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    assert_eq!(owner.start().err(), Some(StartError(ErrorCode::Insecure)));
    assert_eq!(
        Executor::poll(&mut drain),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::Insecure)))
    );
    assert_eq!(transport.driver().starts.get(), 0);
}
