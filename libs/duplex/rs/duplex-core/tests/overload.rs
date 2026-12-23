use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Error, ErrorCode, Limits, ResponseStream, Role};
use duplex_test_support::fixtures::calculator_client::{Add, Count, Log, Phase, Progress, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::future::{poll, poll_ready_output};
use duplex_test_support::{Memory, MemoryQueue, create_recorder};

use crate::support::binary::create_progress;
use crate::support::hub::create_message_recorder;
use crate::support::streams::{WINDOW, create_send_recorder};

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
        stream_window: Some(WINDOW),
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

fn take_items(stream: &mut ResponseStream<Phase, u64, u32>) -> Vec<u32> {
    std::iter::from_fn(|| match poll(&mut pin!(stream.next())) {
        Poll::Ready(item) => item.map(|item| item.expect("each response item is readable")),
        Poll::Pending => None,
    })
    .collect()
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

#[test]
fn should_queue_messages_while_the_response_to_an_open_is_delayed() {
    let (user, calculator, queue) = create_pair();
    let (records, record) = create_recorder();

    user.subscribe::<Progress>(move |progress, _next| {
        record(progress.note.flatten().map(ToOwned::to_owned));
    });
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);
    calculator
        .send(&create_progress(Some(Some("before the open"))))
        .expect("the notification is queued");
    queue.deliver();
    calculator
        .send(&create_progress(Some(Some("after the open"))))
        .expect("the notification is queued");
    queue.resume(Role::Provider);
    advance_to_retry(&queue);

    assert_eq!(
        *records.borrow(),
        ["before the open", "after the open"].map(|note| Some(note.to_owned()))
    );
}

#[test]
fn should_grant_the_initial_credit_of_a_queued_request_after_an_overload() {
    let mut items_during_overload = Vec::new();

    for capacity in 1..100 {
        let (user, calculator, queue) = create_pair_with_stalled_client(capacity);
        let (tasks, _send_records) = create_send_recorder(&calculator);
        let mut stream = user
            .send(&Count { to: 3 })
            .expect("the stream request is queued");

        tasks.run(&queue);

        let mut items = take_items(&mut stream);

        items_during_overload.push(items.clone());
        queue.resume(Role::Client);
        queue.advance(CAPACITY_RETRY);
        tasks.run(&queue);
        items.extend(take_items(&mut stream));

        assert_eq!(items, [1, 2, 3], "with a capacity of {capacity} bytes");
        assert_eq!(poll_ready_output(stream.end()), Ok(6));
    }

    assert!(items_during_overload.contains(&vec![1]));
}

#[test]
fn should_replenish_credit_after_an_overload() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);

    queue.deliver();

    let mut stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, MAX_BUFFERED_BYTES);

    let mut items = take_items(&mut stream);

    tasks.run(&queue);

    let items_during_overload = take_items(&mut stream);

    queue.resume(Role::Client);
    queue.advance(CAPACITY_RETRY);
    tasks.run(&queue);
    items.extend(take_items(&mut stream));

    assert_eq!(items_during_overload, Vec::<u32>::new());
    assert_eq!(items, (1..=WINDOW * 2).collect::<Vec<_>>());
}

#[test]
fn should_cancel_a_request_after_an_overload() {
    let (user, calculator, queue) = create_pair();
    let (tasks, send_records) = create_send_recorder(&calculator);

    queue.deliver();

    let stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, MAX_BUFFERED_BYTES);
    drop(stream);
    tasks.run(&queue);

    let count_during_overload = send_records.borrow().len();

    queue.resume(Role::Client);
    queue.advance(CAPACITY_RETRY);
    tasks.run(&queue);

    assert_eq!(count_during_overload, WINDOW as usize);
    assert_eq!(
        send_records.borrow().last(),
        Some(&Err(Error::Rejection(ErrorCode::Cancellation)))
    );
}

#[test]
fn should_reject_a_request_after_an_overload() {
    let (user, calculator, queue) = create_pair();
    let _records = create_message_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let mut sum = pin!(user.send(&Add { a: 1, b: 2 }).expect("the request is sent"));

    queue.deliver();

    let is_pending_during_overload = poll(&mut sum).is_pending();

    queue.resume(Role::Provider);
    advance_to_retry(&queue);

    assert!(is_pending_during_overload);
    assert_eq!(
        poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::Overload))
    );
}

#[test]
fn should_drop_the_rejections_above_the_limit_of_incoming_items() {
    let (user, calculator, queue) = Memory::create_pair_with_options(ChannelOptions {
        health_check: None,
        limits: Limits {
            incoming_items: 2,
            ..Limits::DEFAULT
        },
        ..ChannelOptions::default()
    });
    let _records = create_message_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let sums: Vec<_> = (0..3)
        .map(|_| {
            let sum = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

            queue.deliver();

            sum
        })
        .collect();

    queue.resume(Role::Provider);
    advance_to_retry(&queue);

    let results: Vec<_> = sums.into_iter().map(|sum| poll(&mut pin!(sum))).collect();
    let rejection = Poll::Ready(Err(Error::Rejection(ErrorCode::Overload)));

    assert_eq!(results, [rejection.clone(), rejection, Poll::Pending]);
}
