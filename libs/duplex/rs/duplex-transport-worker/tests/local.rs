use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_client_driver_worker::ClientWorker;
use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::Clock;
use duplex_test_support::ManualScheduler;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::future::Executor;
use duplex_transport::{ClientProviderPair, Driver, TransportOptions};
use duplex_transport_worker::{MemoryDriver, MemoryPair};

use crate::support::local::{ClientEnd, LocalPair, ProviderEnd};

#[test]
fn should_limit_each_end_to_the_roles_of_its_attachment() {
    let client = ClientEnd::<ManualScheduler>::CAPABILITIES;
    let provider = ProviderEnd::<ManualScheduler>::CAPABILITIES;

    assert!(client.supports(Role::Client, Capabilities::PERSISTENT));
    assert!(!client.contains(Capabilities::PROVIDER));
    assert!(provider.supports(Role::Provider, Capabilities::PERSISTENT));
    assert!(!provider.contains(Capabilities::CLIENT));
    assert_eq!(
        MemoryDriver::<ManualScheduler, ClientProviderPair<ClientWorker, ProviderWorker>>::CAPABILITIES,
        Capabilities::DUPLEX
    );
}

#[test]
fn should_carry_messages_between_the_two_ends_of_a_pair_on_another_transports_scheduler() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = LocalPair::start(scheduler);
    let user = LocalPair::connect(&first);
    let calculator = LocalPair::listen(&second);

    let add_response = user
        .send(&calculator_client::Add { a: 4, b: 5 })
        .expect("the request is sent");

    queue.run_tasks();
    assert_eq!(Executor::poll_ready_output(add_response), Ok(9));

    drop(user);
    drop(first);
    queue.run_tasks();
    assert_eq!(calculator.connection(), None);
    assert_eq!(second.end_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_run_both_roles_on_one_pair_with_mixed_attachments() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = MemoryPair::new(
        scheduler,
        ClientProviderPair::new(ClientWorker, ProviderWorker),
        ClientProviderPair::new(ClientWorker, ProviderWorker),
    )
    .prepare(TransportOptions::default(), TransportOptions::default());
    let first_provider = LocalPair::listen(first.transport());
    let second_provider = LocalPair::listen(second.transport());
    let first_user = LocalPair::connect(first.transport());
    let second_user = LocalPair::connect(second.transport());
    let _first = first.start().unwrap();
    let _second = second.start().unwrap();
    let first_sum = first_user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .unwrap();
    let second_sum = second_user
        .send(&calculator_client::Add { a: 3, b: 4 })
        .unwrap();

    queue.run_tasks();
    assert_eq!(Executor::poll_ready_output(first_sum), Ok(3));
    assert_eq!(Executor::poll_ready_output(second_sum), Ok(7));
    assert!(first_provider.connection().is_some());
    assert!(second_provider.connection().is_some());
}

#[test]
fn should_queue_output_until_both_ends_have_started() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = LocalPair::prepare(scheduler);
    let user = LocalPair::connect(first.transport());
    let calculator = LocalPair::listen(second.transport());

    queue.run_tasks();
    assert_eq!(first.transport().driver().queued_bytes(), 0);

    let first = first.start().unwrap();

    queue.run_tasks();
    assert!(first.driver().queued_bytes() > 0);
    assert!(!first.driver().is_writable());
    assert_eq!(calculator.connection(), None);

    let _second = second.start().unwrap();

    queue.run_tasks();
    assert_eq!(first.driver().queued_bytes(), 0);
    assert!(calculator.connection().is_some());
    assert!(user.connection().is_some());
}

#[test]
fn should_end_the_other_end_when_one_is_dropped_before_its_start() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = LocalPair::prepare(scheduler.clone());

    drop(second);
    assert!(first.start().is_err());

    let (first, second) = LocalPair::prepare(scheduler);
    let retained = second.transport().clone();
    let first = first.start().unwrap();

    drop(second);
    queue.run_tasks();
    assert_eq!(retained.end_reason(), Some(ErrorCode::ClosedChannel));
    assert_eq!(first.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(first.driver().queued_bytes(), 0);
}

#[test]
fn should_keep_the_next_record_with_the_sender_while_a_relay_pauses_reads() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = LocalPair::start(scheduler);
    let (first_relay, first_port) = LocalPair::spawn_relay(&first, Role::Client);
    let (second_relay, second_port) = LocalPair::spawn_relay(&second, Role::Provider);
    let (mut sender, _first_receiver) = first_port.split();
    let (_second_sender, mut receiver) = second_port.split();
    let mut first_relay = pin!(first_relay);
    let mut second_relay = pin!(second_relay);

    for _ in 0..2 {
        assert_eq!(
            Executor::poll_ready_output(sender.send(LocalPair::PING)),
            Ok(())
        );
        assert!(Executor::poll(&mut first_relay).is_pending());
        queue.run_tasks();
    }

    assert!(first.driver().queued_bytes() > 0);
    assert!(!first.driver().is_writable());
    assert!(Executor::poll(&mut pin!(sender.send(LocalPair::PING))).is_pending());

    for _ in 0..2 {
        assert_eq!(
            Executor::poll(&mut pin!(receiver.receive())),
            Poll::Ready(Some(LocalPair::PING.to_vec()))
        );
        assert!(Executor::poll(&mut second_relay).is_pending());
        queue.run_tasks();
    }

    assert_eq!(first.driver().queued_bytes(), 0);
    assert_eq!(Executor::poll_ready_output(sender.flush()), Ok(()));
    assert_eq!(second.end_reason(), None);
}

#[test]
fn should_deliver_the_last_record_before_the_end() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, second) = LocalPair::start(scheduler);
    let user = LocalPair::connect(&first);
    let calculator = LocalPair::listen(&second);

    queue.run_tasks();

    let reasons = Rc::new(RefCell::new(Vec::new()));
    let events = Rc::clone(&reasons);

    calculator.subscribe_close(move |end| events.borrow_mut().push(end.reason()));
    user.close(ErrorCode::Denial);
    drop(user);
    drop(first);
    queue.run_tasks();
    assert_eq!(reasons.borrow().first(), Some(&ErrorCode::Denial));
    assert_eq!(calculator.connection(), None);
    assert_eq!(second.end_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_take_the_time_of_its_scheduler() {
    let (scheduler, queue) = LocalPair::create_scheduler();
    let (first, _second) = LocalPair::start(scheduler);
    let start = first.driver().scheduler().now();

    queue.advance(Duration::from_secs(3));
    assert_eq!(
        first
            .driver()
            .scheduler()
            .now()
            .checked_sub(start)
            .expect("the time goes forward"),
        Duration::from_secs(3)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn should_carry_messages_between_the_two_ends_of_a_pair_on_tokio() {
    use duplex_scheduler::TokioScheduler;
    use duplex_test_support::local::LocalRuntime;

    LocalRuntime::run(async {
        let (first, second) = LocalPair::start(TokioScheduler::new());
        let user = LocalPair::connect(&first);
        let calculator = LocalPair::listen(&second);

        let sum = user
            .send(&calculator_client::Add { a: 20, b: 22 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(42));

        drop(user);
        drop(first);
        tokio::time::timeout(Duration::from_secs(5), async {
            while calculator.connection().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the other end loses its connection");
    });
}
