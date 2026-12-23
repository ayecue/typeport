use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Error, ErrorCode, Role};
use duplex_test_support::fixtures::calculator_client::{Add, Log, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::future::poll_ready_output;
use duplex_test_support::{Memory, MemoryQueue};

use crate::support::hub::create_message_recorder;

const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;
const CAPACITY_RETRY: Duration = Duration::from_millis(10);

type ChannelPair = (
    Channel<User, Memory>,
    Channel<Calculator, Memory>,
    MemoryQueue,
);

fn create_pair() -> ChannelPair {
    Memory::create_pair_with_options(ChannelOptions {
        health_check: None,
        ..ChannelOptions::default()
    })
}

/// The client's `Open` is sent before its transport stalls.
fn create_pair_with_stalled_client(capacity: usize) -> ChannelPair {
    let (user, calculator, queue) = create_pair();

    queue.run_tasks();
    queue.stall(Role::Client, MAX_BUFFERED_BYTES - capacity);

    (user, calculator, queue)
}

fn send_log(user: &Channel<User, Memory>, text: &str) -> Result<(), Error> {
    user.send(&Log { text: text.into() })
}

fn advance_to_retry(queue: &MemoryQueue) {
    queue.advance(CAPACITY_RETRY);
    queue.deliver();
}

#[test]
fn should_accept_a_connection_only_once_the_ack_can_be_written() {
    let (user, calculator, queue) = create_pair();

    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);
    queue.deliver();
    advance_to_retry(&queue);

    let connection_during_overload = calculator.connection();

    queue.resume(Role::Provider);
    advance_to_retry(&queue);

    assert_eq!(connection_during_overload, None);
    assert!(calculator.connection().is_some());
    assert_eq!(user.connection(), calculator.connection());
}

#[test]
fn should_deliver_the_queued_notifications_in_order_after_an_overload() {
    let (user, calculator, queue) = create_pair_with_stalled_client(100);
    let records = create_message_recorder(&calculator);
    let mut expected: Vec<_> = (0..10).map(|index| format!("log {index}")).collect();

    for text in &expected {
        send_log(&user, text).expect("the log is queued");
    }

    queue.deliver();

    let count_during_overload = records.borrow().len();
    let result_during_overload = send_log(&user, "log 10");

    queue.resume(Role::Client);
    send_log(&user, "log 11").expect("the log is sent");
    advance_to_retry(&queue);
    expected.push("log 11".to_owned());

    assert!((1..10).contains(&count_during_overload));
    assert_eq!(
        result_during_overload,
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(*records.borrow(), expected);
}

#[test]
fn should_send_a_queued_request_after_an_overload() {
    let (user, calculator, queue) = create_pair_with_stalled_client(1);
    let records = create_message_recorder(&calculator);

    send_log(&user, "log").expect("the log is queued");

    let sum = user
        .send(&Add { a: 1, b: 2 })
        .expect("the request is queued");
    let canceled_sum = user
        .send(&Add { a: 3, b: 4 })
        .expect("the request is queued");

    queue.deliver();
    drop(canceled_sum);
    queue.resume(Role::Client);
    advance_to_retry(&queue);

    assert_eq!(poll_ready_output(sum), Ok(3));
    assert_eq!(*records.borrow(), ["log", "1+2"]);
}

#[test]
fn should_discard_the_queued_notifications_with_their_connection() {
    let (user, calculator, queue) = create_pair();
    let records = create_message_recorder(&calculator);

    queue.run_tasks();
    queue.stall(Role::Client, MAX_BUFFERED_BYTES);
    send_log(&user, "log").expect("the log is queued");
    queue.deliver();
    calculator.close(ErrorCode::ClosedChannel);
    queue.deliver();
    queue.resume(Role::Client);
    advance_to_retry(&queue);

    assert_eq!(user.close_reason(), Some(ErrorCode::ClosedChannel));
    assert!(records.borrow().is_empty());
}
