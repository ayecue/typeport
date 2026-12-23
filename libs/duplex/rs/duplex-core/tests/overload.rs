use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Error, ErrorCode, Limits, ResponseStream, Role};
use duplex_test_support::fixtures::calculator_client::{
    Add, Count, Log, Phase, Progress, Sum, User,
};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::frames::Frame;
use duplex_test_support::future::{poll, poll_ready_output};
use duplex_test_support::{Memory, MemoryQueue, create_recorder};

use crate::support::binary::create_progress;
use crate::support::hub::create_message_recorder;
use crate::support::streams::{WINDOW, create_send_recorder, store_sum_exchanges};
use crate::support::{
    CONNECTION, add_request, create_batch, create_log_recorder, post_frames, store_add_requests,
};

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

fn create_pair_with_incoming_limit(incoming_items: usize) -> ChannelPair {
    Memory::create_pair_with_options(ChannelOptions {
        health_check: None,
        stream_window: Some(WINDOW),
        limits: Limits {
            incoming_items,
            ..Limits::DEFAULT
        },
        ..ChannelOptions::default()
    })
}

fn find_frames(queue: &MemoryQueue) -> Vec<Frame> {
    queue
        .queued_slices()
        .into_iter()
        .flat_map(|slice| slice.frames)
        .collect()
}

fn take_items(stream: &mut ResponseStream<Phase, u64, u32>) -> Vec<u32> {
    std::iter::from_fn(|| match poll(&mut pin!(stream.next())) {
        Poll::Ready(item) => item.map(|item| item.expect("each response item is readable")),
        Poll::Pending => None,
    })
    .collect()
}

#[test]
fn should_reassemble_a_repeated_open_independently_of_an_active_notification() {
    let (user, calculator, queue) = create_pair();
    let open = find_frames(&queue)
        .into_iter()
        .find(|frame| matches!(frame, Frame::Open { .. }))
        .expect("client opens")
        .to_bytes();
    queue.deliver();
    let logs = create_log_recorder(&calculator);
    send_log(&user, "in progress").unwrap();
    let log = find_frames(&queue)[0].to_bytes();
    queue.take_batches();
    let fragment = |connection, bytes: &[u8], is_last| {
        let frame = Frame::Fragment {
            bytes: bytes.to_vec(),
            is_last,
        };
        queue.post(
            Role::Provider,
            create_batch(Role::Client, connection, vec![frame]).encode(),
        );
    };
    fragment(CONNECTION, &log[..5], false);
    fragment(0, &open[..5], false);
    fragment(0, &open[5..], true);
    for _ in 0..3 {
        queue.step();
    }
    assert!(matches!(find_frames(&queue)[..], [Frame::Ack { .. }]));
    fragment(CONNECTION, &log[5..], true);
    queue.deliver();
    assert_eq!(logs.borrow().as_slice(), ["in progress"]);
}

#[test]
fn should_ignore_an_oversized_duplicate_while_the_original_request_is_pending() {
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
            max_message: Some(64),
            ..ChannelOptions::default()
        });
    let requests = store_add_requests(&calculator);
    let reply = user.send(&Add { a: 1, b: 2 }).unwrap();
    queue.deliver();
    let mut duplicate = add_request(0, 1, 2);
    if let Frame::Message { body, .. } = &mut duplicate {
        body.resize(128, 0);
    }
    queue.post(
        Role::Provider,
        create_batch(Role::Client, CONNECTION, vec![duplicate]).encode(),
    );
    queue.deliver();
    requests.borrow_mut().take().unwrap().1.respond(3);
    queue.deliver();
    assert_eq!(poll_ready_output(reply), Ok(3));
}

#[test]
fn should_ignore_oversized_responses_and_fragments_from_another_connection() {
    let (user, _calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
            max_message: Some(64),
            ..ChannelOptions::default()
        });
    let reply = user.send(&Add { a: 2, b: 3 }).unwrap();
    queue.run_tasks();
    queue.take_batches();
    let stale = vec![
        Frame::ResponseEnd {
            id: 0,
            body: vec![0; 128],
        },
        Frame::Fragment {
            is_last: false,
            bytes: Frame::Message {
                type_id: 0,
                id: None,
                body: vec![0; 40],
            }
            .to_bytes()[..8]
                .to_vec(),
        },
    ];
    for connection in [0, CONNECTION + 1] {
        queue.post(
            Role::Client,
            create_batch(Role::Provider, connection, stale.clone()).encode(),
        );
    }
    post_frames(
        &queue,
        vec![Frame::ResponseEnd {
            id: 0,
            body: vec![10],
        }],
    );
    queue.deliver();
    assert_eq!(poll_ready_output(reply), Ok(5));
}

#[test]
fn should_release_the_exchange_after_an_oversized_final_response() {
    let (user, _calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
            max_message: Some(64),
            limits: Limits {
                pending_items: 1,
                ..Limits::DEFAULT
            },
            ..ChannelOptions::default()
        });
    for frame in [
        Frame::ResponseEnd {
            id: 0,
            body: vec![0; 128],
        },
        Frame::Failure {
            id: 0,
            code: 0,
            body: vec![0; 128],
        },
    ] {
        for fragmented in [false, true] {
            let reply = user
                .send(&Add { a: 2, b: 3 })
                .expect("the previous exchange released its slot");
            assert!(matches!(
                find_frames(&queue)[..],
                [Frame::Message { id: Some(0), .. }]
            ));
            queue.take_batches();
            if fragmented {
                let bytes = frame.to_bytes();
                post_frames(
                    &queue,
                    vec![
                        Frame::Fragment {
                            is_last: false,
                            bytes: bytes[..32].to_vec(),
                        },
                        Frame::Fragment {
                            is_last: true,
                            bytes: bytes[32..].to_vec(),
                        },
                    ],
                );
            } else {
                post_frames(&queue, vec![frame.clone()]);
            }
            queue.deliver();
            assert_eq!(
                poll_ready_output(reply),
                Err(Error::Rejection(ErrorCode::Overload))
            );
        }
    }
    assert!(user.send(&Add { a: 2, b: 3 }).is_ok());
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
    let (user, calculator, queue) = create_pair_with_incoming_limit(2);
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

#[test]
fn should_send_a_rejection_with_a_limit_of_zero_incoming_items() {
    let (user, calculator, queue) = create_pair_with_incoming_limit(0);
    let _records = create_message_recorder(&calculator);

    queue.deliver();

    let sum = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.deliver();

    assert_eq!(
        poll(&mut pin!(sum)),
        Poll::Ready(Err(Error::Rejection(ErrorCode::Overload)))
    );
}

#[test]
fn should_defer_credit_only_for_streams_without_an_end() {
    const ENDED_STREAMS: usize = 5;

    let (user, calculator, queue) = create_pair_with_incoming_limit(ENDED_STREAMS);
    let (tasks, _send_records) = create_send_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let (mut open_terms, open_sum) = user.send(&Sum {}).expect("the stream request is sent");

    tasks.run(&queue);

    let sums: Vec<_> = (0..ENDED_STREAMS)
        .map(|_| {
            let (mut terms, sum) = user.send(&Sum {}).expect("the stream request is sent");

            tasks.run(&queue);
            assert_eq!(poll_ready_output(terms.send(&1)), Ok(()));
            poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
            tasks.run(&queue);

            sum
        })
        .collect();

    queue.resume(Role::Provider);
    queue.advance(CAPACITY_RETRY);

    let credits: Vec<_> = find_frames(&queue)
        .into_iter()
        .filter(|frame| matches!(frame, Frame::MessageCredit { .. }))
        .collect();

    tasks.run(&queue);
    for term in [1, 2] {
        assert_eq!(poll_ready_output(open_terms.send(&term)), Ok(()));
    }

    poll_ready_output(open_terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);

    assert_eq!(
        credits,
        [Frame::MessageCredit {
            id: 0,
            count: WINDOW - 1
        }]
    );
    assert_eq!(poll_ready_output(open_sum), Ok(3));
    for sum in sums {
        assert_eq!(
            poll(&mut pin!(sum)),
            Poll::Ready(Err(Error::Rejection(ErrorCode::Overload)))
        );
    }
}

#[test]
fn should_discard_the_deferred_credit_of_a_stream_canceled_by_its_sender() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let exchange = user.send(&Sum {}).expect("the stream request is sent");

    tasks.run(&queue);
    drop(exchange);
    tasks.run(&queue);
    queue.resume(Role::Provider);
    queue.advance(CAPACITY_RETRY);

    let frames = find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::Failure { id: 0, .. }]),
        "{frames:?}"
    );
}

#[test]
fn should_discard_the_deferred_credit_of_a_canceled_response_stream() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);

    queue.deliver();

    let mut stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, MAX_BUFFERED_BYTES);
    take_items(&mut stream);
    drop(stream);
    queue.resume(Role::Client);
    queue.advance(CAPACITY_RETRY);

    assert_eq!(find_frames(&queue), [Frame::Cancel { id: 0 }]);
}

#[test]
fn should_defer_no_credit_for_a_stream_that_ended_before_its_handler_started() {
    let (user, calculator, queue) = create_pair();
    let exchanges = store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let (mut terms, _sum) = user.send(&Sum {}).expect("the stream request is sent");

    assert_eq!(poll_ready_output(terms.send(&1)), Ok(()));
    poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    queue.deliver();
    queue.resume(Role::Provider);
    queue.advance(CAPACITY_RETRY);

    assert_eq!(exchanges.borrow().len(), 1);
    assert_eq!(find_frames(&queue), []);
}

#[test]
fn should_discard_the_deferred_credit_of_a_stream_that_ended_without_a_reader() {
    let (user, calculator, queue) = create_pair();
    let exchanges = store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let (terms, sum) = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();

    let (incoming_terms, responder) = exchanges.borrow_mut().remove(0);

    drop(incoming_terms);
    poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    queue.deliver();
    queue.resume(Role::Provider);
    queue.advance(CAPACITY_RETRY);

    let frames = find_frames(&queue);

    responder.respond(3);
    queue.deliver();

    assert_eq!(frames, []);
    assert_eq!(poll_ready_output(sum), Ok(3));
}

#[test]
fn should_submit_one_rejection_when_a_sender_cancels_near_the_deadline_under_overload() {
    for (elapsed, expected) in [(999, ErrorCode::Cancellation), (1000, ErrorCode::Timeout)] {
        let (user, calculator, queue) = create_pair();
        let exchanges = store_sum_exchanges(&calculator);
        queue.deliver();
        queue.stall(Role::Provider, MAX_BUFFERED_BYTES);
        let exchange = user.send(&Sum {}).expect("the stream request is sent");
        queue.deliver();
        let (_reader, responder) = exchanges.borrow_mut().remove(0);

        queue.advance(Duration::from_millis(elapsed));
        drop(exchange);
        queue.deliver();
        responder.respond(3);
        queue.advance(CAPACITY_RETRY);
        assert_eq!(find_frames(&queue), []);
        queue.resume(Role::Provider);
        queue.advance(CAPACITY_RETRY);
        let frames = find_frames(&queue);
        assert!(
            matches!(frames[..], [Frame::Failure { id: 0, code, .. }] if code == u32::from(expected)),
            "{frames:?}"
        );
    }
}

#[test]
fn should_discard_the_deferred_credit_of_a_stream_before_its_rejection() {
    let (user, calculator, queue) = create_pair();
    let _exchanges = store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let exchange = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();
    drop(exchange);
    queue.resume(Role::Provider);
    queue.step();

    let frames = find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::Failure { id: 0, .. }]),
        "{frames:?}"
    );
}

#[test]
fn should_discard_the_deferred_credit_of_a_stream_before_its_response() {
    let (user, calculator, queue) = create_pair();
    let exchanges = store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let _exchange = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();
    queue.resume(Role::Provider);

    let (_terms, responder) = exchanges.borrow_mut().remove(0);

    responder.respond(3);

    let frames = find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::ResponseEnd { id: 0, .. }]),
        "{frames:?}"
    );
}
