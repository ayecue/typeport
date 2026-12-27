use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use duplex_channel::{ChannelOptions, Limits, SendOptions};
use duplex_core::{ErrorCode, Role};
use duplex_test_support::fixtures::calculator_client::{Add, Count, Log, Progress, Sum, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::frames::{Frame, Slice};
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};
use duplex_transport::{Bundle, Error, Hub};

use crate::support::binary::BinaryCheck;
use crate::support::hub::HubProbe;
use crate::support::overload::OverloadFixture;
use crate::support::relay::WakeRecorder;
use crate::support::response::{TrackedAdd, TrackedSum};
use crate::support::streams::{StreamFixture, WINDOW};
use crate::support::{CONNECTION, CalculatorFixture};

#[test]
fn should_isolate_duplicate_open_reassembly() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let open = OverloadFixture::find_frames(&queue)
        .into_iter()
        .find(|frame| matches!(frame, Frame::Open { .. }))
        .expect("client opens")
        .to_bytes();

    queue.deliver();

    let logs = CalculatorFixture::create_log_recorder(&calculator);

    OverloadFixture::send_log(&user, "in progress").unwrap();

    let log = OverloadFixture::find_frames(&queue)[0].to_bytes();

    queue.take_batches();

    let fragment = |connection, bytes: &[u8], is_last| {
        let frame = Frame::Fragment {
            bytes: bytes.to_vec(),
            is_last,
        };

        queue.post(
            Role::Provider,
            CalculatorFixture::create_batch(Role::Client, connection, vec![frame]).encode(),
        );
    };

    fragment(CONNECTION, &log[..5], false);
    fragment(0, &open[..5], false);
    fragment(0, &open[5..], true);
    for _ in 0..3 {
        queue.step();
    }

    assert!(matches!(
        OverloadFixture::find_frames(&queue)[..],
        [Frame::Ack { .. }]
    ));
    fragment(CONNECTION, &log[5..], true);
    queue.deliver();
    assert_eq!(logs.borrow().as_slice(), ["in progress"]);
}

#[test]
fn should_reject_a_fragment_that_declares_the_largest_wire_length() {
    let (_user, _calculator, queue) = OverloadFixture::create_pair();
    let mut bytes = CalculatorFixture::create_add_request(37, 1, 2).to_bytes();
    let body = bytes.split_off(2);

    bytes.truncate(1);
    Slice::write_varuint(&mut bytes, u64::from(u32::MAX));
    bytes.extend_from_slice(&body);
    queue.deliver();
    queue.post(
        Role::Provider,
        CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![Frame::Fragment {
                bytes,
                is_last: false,
            }],
        )
        .encode(),
    );
    queue.step();
    queue.run_tasks();
    assert_eq!(
        OverloadFixture::find_frames(&queue),
        [Frame::Failure {
            id: 37,
            code: u32::from(ErrorCode::Overload),
            body: Vec::new(),
        }]
    );
}

#[test]
fn should_ignore_oversized_request_duplicates() {
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
            max_message: Some(64),
            ..ChannelOptions::default()
        });
    let requests = CalculatorFixture::store_add_requests(&calculator);
    let reply = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let mut duplicate = CalculatorFixture::create_add_request(0, 1, 2);

    if let Frame::Message { body, .. } = &mut duplicate {
        body.resize(128, 0);
    }

    queue.post(
        Role::Provider,
        CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![duplicate]).encode(),
    );
    queue.deliver();
    requests.borrow_mut().take().unwrap().1.respond(3);
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(reply), Ok(3));
}

#[test]
fn should_ignore_oversized_cross_connection_frames() {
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
            CalculatorFixture::create_batch(Role::Provider, connection, stale.clone()).encode(),
        );
    }

    CalculatorFixture::post_frames(
        &queue,
        vec![Frame::ResponseEnd {
            id: 0,
            body: vec![10],
        }],
    );
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(reply), Ok(5));
}

#[test]
fn should_release_exchanges_after_oversized_responses() {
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
                OverloadFixture::find_frames(&queue)[..],
                [Frame::Message { id: Some(0), .. }]
            ));
            queue.take_batches();
            if fragmented {
                let bytes = frame.to_bytes();

                CalculatorFixture::post_frames(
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
                CalculatorFixture::post_frames(&queue, vec![frame.clone()]);
            }

            queue.deliver();
            assert_eq!(
                Executor::poll_ready_output(reply),
                Err(Error::Rejection(ErrorCode::Overload))
            );
        }
    }

    assert!(user.send(&Add { a: 2, b: 3 }).is_ok());
}

#[test]
fn should_defer_connection_acceptance_under_load() {
    let (user, calculator, queue) = OverloadFixture::create_pair();

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    queue.deliver();
    OverloadFixture::advance_to_retry(&queue);

    let connection_during_overload = calculator.connection();

    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);

    assert_eq!(connection_during_overload, None);
    assert!(calculator.connection().is_some());
    assert_eq!(user.connection(), calculator.connection());
}

#[test]
fn should_preserve_notification_order_after_overload() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_stalled_client(100);
    let records = HubProbe::create_message_recorder(&calculator);
    let mut expected: Vec<_> = (0..10).map(|index| format!("log {index}")).collect();

    for text in &expected {
        OverloadFixture::send_log(&user, text).expect("the log is queued");
    }

    queue.deliver();

    let count_during_overload = records.borrow().len();
    let result_during_overload = OverloadFixture::send_log(&user, "log 10");

    queue.resume(Role::Client);
    OverloadFixture::send_log(&user, "log 11").expect("the log is sent");
    OverloadFixture::advance_to_retry(&queue);
    expected.push("log 11".to_owned());

    assert!((1..10).contains(&count_during_overload));
    assert_eq!(
        result_during_overload,
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(*records.borrow(), expected);
}

#[test]
fn should_resume_queued_requests_after_overload() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_stalled_client(1);
    let records = HubProbe::create_message_recorder(&calculator);

    OverloadFixture::send_log(&user, "log").expect("the log is queued");

    let sum = user
        .send(&Add { a: 1, b: 2 })
        .expect("the request is queued");
    let canceled_sum = user
        .send(&Add { a: 3, b: 4 })
        .expect("the request is queued");

    queue.deliver();
    drop(canceled_sum);
    queue.resume(Role::Client);
    OverloadFixture::advance_to_retry(&queue);

    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
    assert_eq!(*records.borrow(), ["log", "1+2"]);
}

#[test]
fn should_discard_queued_notifications_on_channel_close() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let records = HubProbe::create_message_recorder(&calculator);

    queue.run_tasks();
    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);
    OverloadFixture::send_log(&user, "log").expect("the log is queued");
    queue.deliver();
    calculator.close(ErrorCode::ClosedChannel);
    queue.deliver();
    queue.resume(Role::Client);
    OverloadFixture::advance_to_retry(&queue);

    assert_eq!(user.close_reason(), Some(ErrorCode::ClosedChannel));
    assert!(records.borrow().is_empty());
}

#[test]
fn should_queue_messages_until_ack() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (records, record) = Recorder::create();

    user.subscribe::<Progress>(move |progress, _next| {
        record(progress.note.flatten().map(ToOwned::to_owned));
    });
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    calculator
        .send(&BinaryCheck::create_progress(Some(Some("before the open"))))
        .expect("the notification is queued");
    queue.deliver();
    calculator
        .send(&BinaryCheck::create_progress(Some(Some("after the open"))))
        .expect("the notification is queued");
    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);

    assert_eq!(
        *records.borrow(),
        ["before the open", "after the open"].map(|note| Some(note.to_owned()))
    );
}

#[test]
fn should_grant_initial_credit_after_overload() {
    let mut items_during_overload = Vec::new();

    for capacity in 1..100 {
        let (user, calculator, queue) = OverloadFixture::create_pair_with_stalled_client(capacity);
        let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
        let mut stream = user
            .send(&Count { to: 3 })
            .expect("the stream request is queued");

        tasks.run(&queue);

        let mut items = OverloadFixture::take_items(&mut stream);

        items_during_overload.push(items.clone());
        queue.resume(Role::Client);
        queue.advance(OverloadFixture::CAPACITY_RETRY);
        tasks.run(&queue);
        items.extend(OverloadFixture::take_items(&mut stream));

        assert_eq!(items, [1, 2, 3], "with a capacity of {capacity} bytes");
        assert_eq!(Executor::poll_ready_output(stream.end()), Ok(6));
    }

    assert!(items_during_overload.contains(&vec![1]));
}

#[test]
fn should_resume_credit_replenishment() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);

    queue.deliver();

    let mut stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut items = OverloadFixture::take_items(&mut stream);

    tasks.run(&queue);

    let items_during_overload = OverloadFixture::take_items(&mut stream);

    queue.resume(Role::Client);
    queue.advance(OverloadFixture::CAPACITY_RETRY);
    tasks.run(&queue);
    items.extend(OverloadFixture::take_items(&mut stream));

    assert_eq!(items_during_overload, Vec::<u32>::new());
    assert_eq!(items, (1..=WINDOW * 2).collect::<Vec<_>>());
}

#[test]
fn should_retry_request_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (tasks, send_records) = StreamFixture::create_send_recorder(&calculator);

    queue.deliver();

    let stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);
    drop(stream);
    tasks.run(&queue);

    let count_during_overload = send_records.borrow().len();

    queue.resume(Role::Client);
    queue.advance(OverloadFixture::CAPACITY_RETRY);
    tasks.run(&queue);

    assert_eq!(count_during_overload, WINDOW as usize);
    assert_eq!(
        send_records.borrow().last(),
        Some(&Err(Error::Rejection(ErrorCode::Cancellation)))
    );
}

#[test]
fn should_count_cancelled_requests_until_dispatch() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(2);
    let _records = HubProbe::create_message_recorder(&calculator);
    let request = Add { a: 1, b: 2 };

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let first = user.send(&request).unwrap();
    let cancelled = user.send(&request).unwrap();

    queue.deliver();
    drop(cancelled);
    queue.deliver();

    let overflow = user.send(&request).unwrap();

    queue.deliver();

    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);
    assert_eq!(Executor::poll_ready_output(first), Ok(3));
    assert_eq!(
        Executor::poll_ready_output(overflow),
        Err(Error::Rejection(ErrorCode::Overload))
    );

    let next = user.send(&request).unwrap();

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(next), Ok(3));
}

#[test]
fn should_limit_notifications_during_saturation() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(2);
    let logs = CalculatorFixture::create_log_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let _request = user.send(&Add { a: 1, b: 2 }).unwrap();

    OverloadFixture::send_log(&user, "first").unwrap();
    queue.deliver();
    assert_eq!(calculator.close_reason(), None);
    OverloadFixture::send_log(&user, "overflow").unwrap();
    queue.deliver();
    assert_eq!(calculator.close_reason(), Some(ErrorCode::Overload));
    assert!(logs.borrow().is_empty());
}

#[test]
fn should_retry_version_refusal() {
    let (_client, transport, queue) = Memory::create_transports();
    let _provider = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let version = duplex_test_support::frames::Version {
        major: 99,
        minor: 0,
    };
    let open = Frame::Open {
        id: 42,
        core: version,
        protocol: version,
        fingerprint: 0,
        payload: vec![],
    };

    for _ in 0..2 {
        queue.post(
            Role::Provider,
            CalculatorFixture::create_batch(Role::Client, 0, vec![open.clone()]).encode(),
        );
        queue.deliver();
    }

    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    queue.resume(Role::Provider);
    queue.advance(OverloadFixture::CAPACITY_RETRY);
    assert!(
        matches!(OverloadFixture::find_frames(&queue).as_slice(), [Frame::Refuse {id:42,reason,..}] if *reason == u32::from(ErrorCode::VersionMismatch))
    );
    assert!(Executor::poll(&mut drain).is_ready());
}

#[test]
fn should_release_stream_capacity_on_send_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let _exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();

    let (mut terms, _sum) = user.send(&Sum {}).unwrap();

    queue.deliver();
    for granted in [false, true] {
        queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);
        {
            let mut item = pin!(terms.send(&1));

            assert!(Executor::poll(&mut item).is_pending());
            if granted {
                queue.resume(Role::Client);
                queue.notify_capacity(Role::Client);
            }
        }

        queue.resume(Role::Client);
        assert_eq!(Executor::poll_ready_output(terms.send(&2)), Ok(()));
        queue.deliver();
    }

    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut end = pin!(terms.finish());

    assert!(Executor::poll(&mut end).is_pending());
    queue.resume(Role::Client);
    OverloadFixture::advance_to_retry(&queue);
    assert_eq!(Executor::poll(&mut end), Poll::Ready(Ok(())));
}

#[test]
fn should_honor_a_lone_stream_grant_when_a_sibling_starts_writing() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let _exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();

    let (mut first, _first_sum) = user.send(&Sum {}).unwrap();
    let (mut second, _second_sum) = user.send(&Sum {}).unwrap();

    queue.deliver();
    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut second_item = pin!(second.send(&2));

    {
        let mut first_item = pin!(first.send(&1));

        assert!(Executor::poll(&mut first_item).is_pending());
        queue.resume(Role::Client);
        queue.notify_capacity(Role::Client);

        // The only waker was removed to grant first_item. Its sibling must still wait.
        assert!(Executor::poll(&mut second_item).is_pending());
        queue.notify_capacity(Role::Client);
        assert_eq!(Executor::poll(&mut first_item), Poll::Ready(Ok(())));
    }

    queue.notify_capacity(Role::Client);

    let mut next = pin!(first.send(&3));

    assert!(Executor::poll(&mut next).is_pending());
    assert_eq!(Executor::poll(&mut second_item), Poll::Ready(Ok(())));
    queue.notify_capacity(Role::Client);
    assert_eq!(Executor::poll(&mut next), Poll::Ready(Ok(())));
}

#[test]
fn should_rotate_stream_and_response_grants() {
    use duplex_test_support::fixtures::calculator_provider as provider;

    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);
    let (writers, record) = Recorder::create();

    calculator.handle(move |_: provider::Count, responder, _| {
        record(responder.start(provider::Phase::Active));
    });
    queue.deliver();

    let mut streams = [0, 1].map(|_| user.send(&Count { to: 20 }).unwrap());
    let sum = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let (_, responder) = requests.borrow_mut().take().unwrap();
    let mut response = pin!(responder.respond_with(|| 3));
    let mut completed = None;
    let mut writers = writers.borrow_mut();
    let mut sends: Vec<_> = writers
        .iter_mut()
        .map(|writer| {
            Box::pin(async {
                for item in 0..20 {
                    writer.send(item).await.unwrap();
                }
            })
        })
        .collect();

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    for send in &mut sends {
        assert!(Executor::poll(send).is_pending());
    }

    assert!(Executor::poll(&mut response).is_pending());

    let mut counts = [0, 0];

    for turn in 1..=17 {
        queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES - 1);
        queue.notify_capacity(Role::Provider);
        for send in &mut sends {
            assert!(Executor::poll(send).is_pending());
            queue.run_tasks();
        }

        if completed.is_none()
            && let Poll::Ready(result) = Executor::poll(&mut response)
        {
            result.unwrap();
            completed = Some(turn);
        }

        queue.deliver();
        for (stream, count) in streams.iter_mut().zip(&mut counts) {
            *count += OverloadFixture::take_items(stream).len();
        }

        queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
        queue.deliver();
    }

    assert_eq!(counts, [8, 8]);
    assert!(matches!(completed, Some(1..=3)));
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
}

#[test]
fn should_wait_for_stream_capacity_during_a_response_grant() {
    use duplex_test_support::fixtures::calculator_provider as provider;

    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);
    let (writers, record) = Recorder::create();

    calculator.handle(move |_: provider::Count, responder, _| {
        record(responder.start(provider::Phase::Active));
    });
    queue.deliver();

    let mut stream = user.send(&Count { to: 3 }).unwrap();
    let first = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let mut items = writers.borrow_mut().pop().unwrap();
    let (_, responder) = requests.borrow_mut().take().unwrap();

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut response = pin!(responder.respond_with(|| 3));

    assert!(Executor::poll(&mut response).is_pending());
    queue.resume(Role::Provider);
    queue.notify_capacity(Role::Provider);
    {
        let mut item = pin!(items.send(1));
        let wake = Arc::new(WakeRecorder::default());
        let waker = Waker::from(Arc::clone(&wake));

        assert!(Executor::poll(&mut item).is_pending());
        assert!(
            item.as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
        assert_eq!(Executor::poll(&mut response), Poll::Ready(Ok(())));
        queue.deliver();
        assert!(wake.was_woken());
        assert_eq!(Executor::poll(&mut item), Poll::Ready(Ok(())));
    }

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(first), Ok(3));
    assert_eq!(OverloadFixture::take_items(&mut stream), [1]);
    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    {
        let mut batch = pin!(items.send_all([2, 3]));

        assert!(Executor::poll(&mut batch).is_pending());
        queue.resume(Role::Provider);
        OverloadFixture::advance_to_retry(&queue);
        assert_eq!(Executor::poll(&mut batch), Poll::Ready(Ok(())));
    }

    queue.deliver();
    assert_eq!(OverloadFixture::take_items(&mut stream), [2, 3]);
}

#[test]
fn should_defer_stream_completion() {
    use duplex_test_support::fixtures::calculator_provider as provider;

    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (writers, record) = Recorder::create();

    calculator.handle(move |_: provider::Count, responder, _| {
        record(responder.start(provider::Phase::Active));
    });
    queue.deliver();

    let stream = user.send(&Count { to: 0 }).unwrap();

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    writers.borrow_mut().pop().unwrap().end(42);

    let mut result = pin!(stream.end());

    queue.deliver();
    assert!(Executor::poll(&mut result).is_pending());
    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);
    assert_eq!(Executor::poll_ready_output(result), Ok(42));
}

#[test]
fn should_detach_pending_close_on_transport_failure() {
    let (_user, calculator, queue) = OverloadFixture::create_pair();

    queue.deliver();

    let provider = queue.transport(Role::Provider);

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    calculator.close(ErrorCode::ClosedChannel);

    assert!(provider.has_channel(crate::support::CHANNEL, Role::Provider));
    provider
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::Denial);
    assert!(!provider.has_channel(crate::support::CHANNEL, Role::Provider));
}

#[test]
fn should_wake_drain_on_request_withdrawal() {
    let (user, _calculator, queue) = OverloadFixture::create_pair_with_stalled_client(0);
    let request = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let mut drain = pin!(user.drain());
    let recorder = Arc::new(WakeRecorder::default());
    let waker = Waker::from(Arc::clone(&recorder));

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    drop(request);
    queue.run_tasks();
    assert!(recorder.was_woken());
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_apply_batch_cancellations_before_dispatch() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);
    let (observations, record) = Recorder::create();

    calculator.subscribe::<duplex_test_support::fixtures::calculator_provider::Log<'static>>(
        move |_, _| {
            record(requests.borrow().as_ref().unwrap().1.is_complete());
        },
    );
    queue.deliver();

    let active = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let queued = user.send(&Add { a: 2, b: 2 }).unwrap();

    OverloadFixture::send_log(&user, "later").unwrap();
    queue.deliver();
    drop(queued);
    drop(active);
    queue.deliver();
    assert_eq!(*observations.borrow(), [true]);
}

#[test]
fn should_resume_after_head_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let records = CalculatorFixture::create_log_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let first = user.send(&Add { a: 1, b: 2 }).unwrap();

    OverloadFixture::send_log(&user, "first").unwrap();

    let second = user.send(&Add { a: 3, b: 4 }).unwrap();

    OverloadFixture::send_log(&user, "second").unwrap();
    queue.deliver();

    let hub = Hub::current();

    assert_eq!(hub.incoming_count(), 4);
    drop(first);
    queue.deliver();
    assert_eq!(*records.borrow(), ["first"]);
    assert_eq!(hub.incoming_count(), 2);
    drop(second);
    queue.deliver();
    assert_eq!(*records.borrow(), ["first", "second"]);
    assert_eq!(hub.incoming_count(), 0);
}

#[test]
fn should_resume_notifications_after_request_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let records = CalculatorFixture::create_log_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let request = user.send(&Add { a: 1, b: 2 }).unwrap();

    OverloadFixture::send_log(&user, "later").unwrap();
    queue.deliver();
    assert!(records.borrow().is_empty());
    drop(request);
    queue.deliver();
    assert_eq!(*records.borrow(), ["later"]);
}

#[test]
fn should_complete_competing_bundles() {
    let (user, _calculator, queue) = OverloadFixture::create_pair();

    queue.deliver();

    let transport = queue.transport(Role::Client);
    let channel = crate::support::CHANNEL + 1;
    let mut port = None;
    let mut relay =
        duplex_relay::Relay::spawn_channel(&transport, channel, Role::Provider, |p| port = Some(p));
    let (mut sender, _receiver) = port.unwrap().split();
    let mut batch = CalculatorFixture::create_batch(
        Role::Provider,
        CONNECTION,
        vec![Frame::ResponseEnd {
            id: 0,
            body: vec![6],
        }],
    );

    batch.channel = channel;

    let bytes = batch.encode();

    queue.defer_completion(Role::Client);

    let log = Log {
        text: "x".repeat(64_000).into(),
    };
    let send = || {
        user.send_with(
            &log,
            SendOptions {
                bundle: Some(Bundle::Key(2)),
            },
        )
        .unwrap();
    };

    send();
    send();
    assert_eq!(
        Executor::poll(&mut pin!(sender.send(&bytes))),
        Poll::Ready(Ok(()))
    );
    assert!(Executor::poll(&mut relay).is_pending());
    for _ in 0..4 {
        send();
        transport.driver().complete_write();
    }

    assert_eq!(
        queue
            .queued_slices()
            .iter()
            .filter(|s| s.channel == channel)
            .count(),
        1
    );
    assert_eq!(
        Executor::poll(&mut pin!(sender.flush())),
        Poll::Ready(Ok(()))
    );
}

#[test]
fn should_resume_pending_responses() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);

    queue.deliver();

    let mut sum = pin!(user.send(&Add { a: 1, b: 2 }).unwrap());

    queue.deliver();

    let (_, responder) = requests.borrow_mut().take().unwrap();

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    responder.respond(3);
    queue.deliver();
    assert!(Executor::poll(&mut sum).is_pending());

    let mut drain = pin!(calculator.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
}

#[test]
fn should_prioritize_waiting_relays_over_direct_sends() {
    OverloadFixture::check_direct_write(0);
    OverloadFixture::check_direct_write(256);
}

#[test]
fn should_retry_open_after_a_response_grant() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);

    queue.deliver();

    let first = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let (_, responder) = requests.borrow_mut().take().unwrap();

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut response = pin!(responder.respond_with(|| 3));

    assert!(Executor::poll(&mut response).is_pending());
    queue.resume(Role::Provider);

    let transport = queue.transport(Role::Provider);

    transport.downgrade().resume_writes();

    let reverse =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let peer = duplex_provider::Provider::<Calculator, _>::new(
        &queue.transport(Role::Client),
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let records = HubProbe::create_message_recorder(&peer);
    let second = reverse.send(&Add { a: 3, b: 4 }).unwrap();

    queue.deliver();

    let mut drain = pin!(transport.drain());

    assert!(Executor::poll(&mut drain).is_pending());
    assert_eq!(Executor::poll(&mut response), Poll::Ready(Ok(())));
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(first), Ok(3));
    assert_eq!(*records.borrow(), ["3+4"]);
    assert_eq!(Executor::poll_ready_output(second), Ok(7));
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_reserve_capacity_for_a_response_builder() {
    for cancel in [false, true] {
        let (user, calculator, queue) = OverloadFixture::create_pair();
        let requests = CalculatorFixture::store_add_requests(&calculator);

        queue.deliver();

        let _request = user.send(&Add { a: 1, b: 2 }).unwrap();

        queue.deliver();

        let (_, responder) = requests.borrow_mut().take().unwrap();
        let transport = queue.transport(Role::Provider);
        let mut port = None;
        let mut relay = duplex_relay::Relay::spawn_channel(
            &transport,
            crate::support::CHANNEL,
            Role::Client,
            |p| {
                port = Some(p);
            },
        );
        let (mut sender, _receiver) = port.unwrap().split();
        let bytes = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![CalculatorFixture::create_add_request(0, 1, 2)],
        )
        .encode();

        queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

        let mut response = Box::pin(responder.respond_with(|| 3));

        assert!(Executor::poll(&mut response).is_pending());
        assert_eq!(
            Executor::poll(&mut pin!(sender.send(&bytes))),
            Poll::Ready(Ok(()))
        );
        assert!(Executor::poll(&mut relay).is_pending());
        queue.stall(
            Role::Provider,
            OverloadFixture::MAX_BUFFERED_BYTES - bytes.len(),
        );
        transport.downgrade().resume_writes();
        queue.run_tasks();
        assert_eq!(queue.queued_slices(), []);
        if cancel {
            drop(response);
        } else {
            assert_eq!(Executor::poll(&mut response), Poll::Ready(Ok(())));
        }

        queue.resume(Role::Provider);
        queue.run_tasks();
        assert_eq!(
            Executor::poll(&mut pin!(sender.flush())),
            Poll::Ready(Ok(()))
        );
    }
}

#[test]
fn should_defer_response_construction() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let requests = CalculatorFixture::store_add_requests(&calculator);

    queue.deliver();

    let sum = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let (_, responder) = requests.borrow_mut().take().unwrap();
    let build_count = std::cell::Cell::new(0);
    let mut write = pin!(responder.respond_with(|| {
        build_count.set(build_count.get() + 1);
        3
    }));

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    for _ in 0..100 {
        assert!(Executor::poll(&mut write).is_pending());
        OverloadFixture::advance_to_retry(&queue);
    }

    assert_eq!(build_count.get(), 0);
    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);
    assert_eq!(Executor::poll(&mut write), Poll::Ready(Ok(())));
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
    assert_eq!(build_count.get(), 1);
}

#[test]
fn should_release_deferred_values_on_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (responders, record) = Recorder::create();

    calculator.handle(move |_: TrackedAdd, responder, _| record(responder));
    queue.deliver();

    let _request = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let responder = responders.borrow_mut().pop().unwrap();
    let value = Rc::new(3);
    let pending = Rc::downgrade(&value);

    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
    responder.respond(TrackedSum(value));
    assert_eq!(pending.strong_count(), 1);

    let cancel =
        CalculatorFixture::create_batch(Role::Client, CONNECTION, vec![Frame::Cancel { id: 0 }]);

    queue
        .transport(Role::Provider)
        .downgrade()
        .receive(cancel.encode());
    assert_eq!(pending.strong_count(), 0);
}

#[test]
fn should_cancel_pending_response_builders() {
    for disconnect in [true, false] {
        let (user, calculator, queue) = OverloadFixture::create_pair();
        let requests = CalculatorFixture::store_add_requests(&calculator);

        queue.deliver();

        let sum = user.send(&Add { a: 1, b: 2 }).unwrap();

        queue.deliver();

        let (_, responder) = requests.borrow_mut().take().unwrap();

        queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

        let mut write =
            pin!(responder.respond_with(|| panic!("response built after cancellation")));

        assert!(Executor::poll(&mut write).is_pending());
        if disconnect {
            calculator.close(ErrorCode::ConnectionLoss);
        } else {
            drop(sum);
            queue.deliver();
        }

        assert!(matches!(Executor::poll(&mut write), Poll::Ready(Err(_))));
    }
}

#[test]
fn should_defer_synchronous_handlers() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let records = HubProbe::create_message_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let mut sum = pin!(user.send(&Add { a: 1, b: 2 }).expect("the request is sent"));

    queue.deliver();

    let is_pending_during_overload = Executor::poll(&mut sum).is_pending();

    assert!(records.borrow().is_empty());

    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);

    assert!(is_pending_during_overload);
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
    assert_eq!(*records.borrow(), ["1+2"]);
}

#[test]
fn should_limit_deferred_rejections() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(2);
    let _records = HubProbe::create_message_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let sums: Vec<_> = (0..4)
        .map(|_| {
            let sum = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

            queue.deliver();

            sum
        })
        .collect();

    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);

    let results: Vec<_> = sums
        .into_iter()
        .map(|sum| Executor::poll(&mut pin!(sum)))
        .collect();
    let rejection = Poll::Ready(Err(Error::Rejection(ErrorCode::Overload)));

    assert_eq!(
        results,
        [
            Poll::Ready(Ok(3)),
            Poll::Ready(Ok(3)),
            rejection.clone(),
            rejection
        ]
    );
}

#[test]
fn should_close_on_rejection_overflow() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(2);
    let _records = HubProbe::create_message_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let sums: Vec<_> = (0..5)
        .map(|_| user.send(&Add { a: 1, b: 2 }).unwrap())
        .collect();

    queue.deliver();
    assert_eq!(calculator.close_reason(), Some(ErrorCode::Overload));
    queue.resume(Role::Provider);
    OverloadFixture::advance_to_retry(&queue);
    for sum in sums {
        assert_eq!(
            Executor::poll_ready_output(sum),
            Err(Error::ChannelEnd(ErrorCode::Overload))
        );
    }
}

#[test]
fn should_close_when_a_rejection_exceeds_the_frame_limit() {
    for stalled in [false, true] {
        let (user, calculator, queue) =
            Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
                max_message: Some(1),
                ..ChannelOptions::default()
            });

        if stalled {
            queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);
        }

        queue.post(
            Role::Provider,
            CalculatorFixture::create_batch(
                Role::Client,
                CONNECTION,
                vec![CalculatorFixture::create_add_request(0, 1, 2)],
            )
            .encode(),
        );
        queue.deliver();
        if stalled {
            queue.resume(Role::Provider);
            OverloadFixture::advance_to_retry(&queue);
        }

        assert_eq!(calculator.close_reason(), Some(ErrorCode::Overload));
        assert_eq!(user.close_reason(), Some(ErrorCode::Overload));
    }
}

#[test]
fn should_reject_requests_at_zero_incoming_limit() {
    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(0);
    let _records = HubProbe::create_message_recorder(&calculator);

    queue.deliver();

    let sum = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.deliver();

    assert_eq!(
        Executor::poll(&mut pin!(sum)),
        Poll::Ready(Err(Error::Rejection(ErrorCode::Overload)))
    );
}

#[test]
fn should_defer_credit_only_for_active_streams() {
    const ENDED_STREAMS: usize = 5;

    let (user, calculator, queue) = OverloadFixture::create_pair_with_incoming_limit(ENDED_STREAMS);
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let (mut open_terms, open_sum) = user.send(&Sum {}).expect("the stream request is sent");

    tasks.run(&queue);

    let sums: Vec<_> = (0..ENDED_STREAMS)
        .map(|_| {
            let (mut terms, sum) = user.send(&Sum {}).expect("the stream request is sent");

            tasks.run(&queue);
            assert_eq!(Executor::poll_ready_output(terms.send(&1)), Ok(()));
            Executor::poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
            tasks.run(&queue);

            sum
        })
        .collect();

    queue.resume(Role::Provider);
    queue.advance(OverloadFixture::CAPACITY_RETRY);

    let credits: Vec<_> = OverloadFixture::find_frames(&queue)
        .into_iter()
        .filter(|frame| matches!(frame, Frame::MessageCredit { .. }))
        .collect();

    tasks.run(&queue);
    for term in [1, 2] {
        assert_eq!(Executor::poll_ready_output(open_terms.send(&term)), Ok(()));
    }

    Executor::poll_ready_output(open_terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);

    assert_eq!(
        credits,
        [Frame::MessageCredit {
            id: 0,
            count: WINDOW - 1
        }]
    );
    assert_eq!(Executor::poll_ready_output(open_sum), Ok(3));
    for sum in sums {
        assert_eq!(Executor::poll_ready_output(sum), Ok(1));
    }
}

#[test]
fn should_discard_credit_on_sender_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let exchange = user.send(&Sum {}).expect("the stream request is sent");

    tasks.run(&queue);
    drop(exchange);
    tasks.run(&queue);
    queue.resume(Role::Provider);
    queue.advance(OverloadFixture::CAPACITY_RETRY);

    let frames = OverloadFixture::find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::Failure { id: 0, .. }]),
        "{frames:?}"
    );
}

#[test]
fn should_discard_credit_on_response_cancellation() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);

    queue.deliver();

    let mut stream = user
        .send(&Count { to: WINDOW * 2 })
        .expect("the stream request is sent");

    tasks.run(&queue);
    queue.stall(Role::Client, OverloadFixture::MAX_BUFFERED_BYTES);
    OverloadFixture::take_items(&mut stream);
    drop(stream);
    queue.resume(Role::Client);
    queue.advance(OverloadFixture::CAPACITY_RETRY);

    assert_eq!(
        OverloadFixture::find_frames(&queue),
        [Frame::Cancel { id: 0 }]
    );
}

#[test]
fn should_skip_credit_for_completed_inputs() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let (mut terms, _sum) = user.send(&Sum {}).expect("the stream request is sent");

    assert_eq!(Executor::poll_ready_output(terms.send(&1)), Ok(()));
    Executor::poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    queue.deliver();
    queue.resume(Role::Provider);
    queue.advance(OverloadFixture::CAPACITY_RETRY);

    assert_eq!(exchanges.borrow().len(), 1);
    assert_eq!(OverloadFixture::find_frames(&queue), []);
}

#[test]
fn should_discard_unread_stream_credit_on_completion() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let (terms, sum) = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();

    let (incoming_terms, responder) = exchanges.borrow_mut().remove(0);

    drop(incoming_terms);
    Executor::poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    queue.deliver();
    queue.resume(Role::Provider);
    queue.advance(OverloadFixture::CAPACITY_RETRY);

    let frames = OverloadFixture::find_frames(&queue);

    responder.respond(3);
    queue.deliver();

    assert_eq!(frames, []);
    assert_eq!(Executor::poll_ready_output(sum), Ok(3));
}

#[test]
fn should_reject_once_on_cancellation_near_timeout() {
    for (elapsed, expected) in [(999, ErrorCode::Cancellation), (1000, ErrorCode::Timeout)] {
        let (user, calculator, queue) = OverloadFixture::create_pair();
        let exchanges = StreamFixture::store_sum_exchanges(&calculator);

        queue.deliver();
        queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

        let exchange = user.send(&Sum {}).expect("the stream request is sent");

        queue.deliver();

        let (_reader, responder) = exchanges.borrow_mut().remove(0);

        queue.advance(Duration::from_millis(elapsed));
        drop(exchange);
        queue.deliver();
        responder.respond(3);
        queue.advance(OverloadFixture::CAPACITY_RETRY);
        assert_eq!(OverloadFixture::find_frames(&queue), []);
        queue.resume(Role::Provider);
        queue.advance(OverloadFixture::CAPACITY_RETRY);

        let frames = OverloadFixture::find_frames(&queue);

        assert!(
            matches!(frames[..], [Frame::Failure { id: 0, code, .. }] if code == u32::from(expected)),
            "{frames:?}"
        );
    }
}

#[test]
fn should_discard_credit_before_rejection() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let _exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let exchange = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();
    drop(exchange);
    queue.resume(Role::Provider);
    queue.step();

    let frames = OverloadFixture::find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::Failure { id: 0, .. }]),
        "{frames:?}"
    );
}

#[test]
fn should_discard_credit_before_responding() {
    let (user, calculator, queue) = OverloadFixture::create_pair();
    let exchanges = StreamFixture::store_sum_exchanges(&calculator);

    queue.deliver();
    queue.stall(Role::Provider, OverloadFixture::MAX_BUFFERED_BYTES);

    let _exchange = user.send(&Sum {}).expect("the stream request is sent");

    queue.deliver();
    queue.resume(Role::Provider);

    let (_terms, responder) = exchanges.borrow_mut().remove(0);

    responder.respond(3);

    let frames = OverloadFixture::find_frames(&queue);

    assert!(
        matches!(frames[..], [Frame::ResponseEnd { id: 0, .. }]),
        "{frames:?}"
    );
}
