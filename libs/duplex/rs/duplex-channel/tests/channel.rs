use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::{ChannelOptions, Health};
use duplex_core::{ErrorCode, HealthCheck, Role};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{
    Add, Divide, DivisionFailure, Progress, User, UserChannel,
};
use duplex_test_support::fixtures::calculator_provider::{
    self as provider, Calculator, CalculatorRouter,
};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};
use duplex_transport::Error;

use crate::support::{CONNECTION, CalculatorFixture, Logger};

#[test]
fn should_settle_an_invalid_rejection_without_a_violation() {
    use duplex_channel::Exchange;
    use duplex_core::Message;

    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    calculator.handle(|add: provider::Add, responder, _| {
        if add.a == 0 {
            <provider::Add as Message>::Exchange::reject(responder, ErrorCode::Invalid);
        } else {
            responder.respond(add.a + add.b);
        }
    });

    let invalid = user.send(&Add { a: 0, b: 2 }).unwrap();
    let valid = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(invalid),
        Err(Error::Rejection(ErrorCode::HandlerFailure))
    );
    assert_eq!(Executor::poll_ready_output(valid), Ok(3));
}

#[test]
fn should_wait_for_the_task_to_end_before_posting() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&CalculatorFixture::create_log("adding"))
        .expect("the log notification is sent");
    assert_eq!(queue.take_batches(), Vec::<Vec<u8>>::new());
}

#[test]
fn should_post_a_full_batch_at_once() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&CalculatorFixture::create_log(&"x".repeat(70_000)))
        .expect("the log notification is sent");
    assert_eq!(queue.take_batches().len(), 1);
}

#[test]
fn should_defer_pending_fragments_and_small_writes_to_the_scheduled_flush() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.send(&CalculatorFixture::create_log(&"x".repeat(256 * 1024)))
        .unwrap();
    assert_eq!(queue.take_batches().len(), 1);
    for _ in 0..8 {
        user.send(&CalculatorFixture::create_log("small")).unwrap();
    }

    assert_eq!(queue.take_batches(), Vec::<Vec<u8>>::new());
    user.send(&CalculatorFixture::create_log(&"x".repeat(64 * 1024)))
        .unwrap();
    assert_eq!(queue.take_batches().len(), 1);
    assert!(queue.take().len() >= 4);
}

#[test]
fn should_carry_a_message_past_a_batch_in_batches_of_a_batch_at_most() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let log_records = CalculatorFixture::create_log_recorder(&calculator);
    let text = "x".repeat(1 << 20);

    user.send(&CalculatorFixture::create_log(&text))
        .expect("the log notification is sent");

    let posted_batches = queue.deliver_bytes();

    assert!(posted_batches.len() > 16);
    assert!(
        posted_batches
            .iter()
            .all(|batch| batch.len() <= 64 * 1024 + 16)
    );
    assert_eq!(*log_records.borrow(), [text]);
}

#[test]
fn should_fail_a_message_past_the_most_a_message_takes_and_send_nothing() {
    let options = ChannelOptions {
        max_message: Some(1024),
        ..ChannelOptions::default()
    };
    let (user, _calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(options);

    let send_result = user.send(&CalculatorFixture::create_log(&"x".repeat(2048)));

    assert_eq!(
        send_result.err(),
        Some(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(queue.take_batches(), Vec::<Vec<u8>>::new());
}

#[test]
fn should_resolve_a_reply_once_the_peer_replies() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let request_slot = CalculatorFixture::store_add_requests(&calculator);
    let mut reply = user.send(&Add { a: 2, b: 2 }).expect("the request is sent");

    queue.deliver();

    let _ = Executor::poll(&mut reply);
    let (add, response) = request_slot
        .borrow_mut()
        .take()
        .expect("the calculator received the add request");

    response.respond(add.a * add.b);
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(reply), Ok(4));
}

#[test]
fn should_fail_failed_and_unresponded_requests() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    calculator.handle(|_: provider::Add, response, _next| drop(response));
    calculator.handle(|_: provider::Divide, response, _next| {
        response.fail(provider::DivisionFailure::ByZero);
    });

    let unresolved_request = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");
    let failed_request = user
        .send(&Divide {
            dividend: 1,
            divisor: 0,
            precision: None,
        })
        .expect("the request is sent");

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(failed_request),
        Err(Error::Failure(DivisionFailure::ByZero))
    );
    assert_eq!(
        Executor::poll_ready_output(unresolved_request),
        Err(Error::Rejection(ErrorCode::DroppedMessage))
    );
}

#[test]
fn should_tell_a_removed_health_listener_no_more_changes() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let (records, record) = Recorder::create();
    let id = user.subscribe_health(record);
    let health_changes = CalculatorFixture::create_health_recorder(&user);

    user.remove_hook(id);
    for _ in 0..3 {
        user.check();
    }

    queue.deliver();
    assert!(records.borrow().is_empty());
    assert_eq!(
        *health_changes.borrow(),
        [Health::Unhealthy, Health::Healthy]
    );
}

#[test]
fn should_post_at_once_on_close() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    user.close(ErrorCode::ClosedChannel);

    let posted_batches = queue.take_batches();

    assert_eq!(posted_batches.len(), 1);
}

#[test]
fn should_fail_pending_requests_when_the_client_drops() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let reply = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    drop(user);
    assert_eq!(
        Executor::poll_ready_output(reply),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );
    assert_eq!(
        queue.queued_slices(),
        [CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![
                CalculatorFixture::create_add_request(0, 1, 2),
                Frame::Close {
                    reason: u32::from(ErrorCode::ClosedChannel)
                }
            ]
        )]
    );
}

#[test]
fn should_resolve_closed_with_the_reason_once_closed() {
    let (user, _calculator, _queue) = Memory::create_connected_pair::<User, Calculator>();
    let mut close_future = user.close_event();
    let close_poll = Executor::poll(&mut close_future);

    user.close(ErrorCode::Panic);
    assert!(close_poll.is_pending());
    assert_eq!(Executor::poll_ready_output(close_future), ErrorCode::Panic);
    assert_eq!(
        Executor::poll_ready_output(user.close_event()),
        ErrorCode::Panic
    );
}

#[test]
fn should_run_the_health_check_on_a_timer_of_the_driver() {
    let health_off_options = ChannelOptions::without_health_checks();
    let (_user, _calculator, checked_queue) = Memory::create_pair::<User, Calculator>();
    let (_user, _calculator, unchecked_queue) =
        Memory::create_pair_with_options::<User, Calculator>(health_off_options);

    checked_queue.run_tasks();
    unchecked_queue.run_tasks();

    let interval = HealthCheck::default().interval;

    assert_eq!(checked_queue.timers(), [interval, interval]);
    assert_eq!(unchecked_queue.timers(), [] as [std::time::Duration; 0]);
}

#[test]
fn should_end_the_providers_connection_when_the_client_drops() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let _reply = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    drop(user);
    queue.deliver();
    assert_eq!(calculator.connection(), None);
}

#[test]
fn should_drop_a_response_for_an_ended_connection() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let request_slot = CalculatorFixture::store_add_requests(&calculator);
    let _reply = user.send(&Add { a: 2, b: 2 }).expect("the request is sent");

    queue.deliver();
    user.close(ErrorCode::ClosedChannel);
    queue.deliver();

    let (add, response) = request_slot
        .borrow_mut()
        .take()
        .expect("the calculator received the add request");

    response.respond(add.a + add.b);
    assert_eq!(queue.queued_batches(), Vec::<Vec<u8>>::new());
}

#[test]
fn should_send_through_the_peers_channel_trait_without_the_drivers_type() {
    let (user, _calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
        Adder.attach(provider);
    });
    let channel: Rc<dyn UserChannel> = Rc::new(user);

    let add_response = channel
        .send_add(&Add { a: 2, b: 3 })
        .expect("the request is sent");

    queue.deliver();
    assert_eq!(Executor::poll_ready_output(add_response), Ok(5));
}

#[test]
fn should_invalidate_responders_before_close_dispatch() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let requests = CalculatorFixture::store_add_requests(&calculator);
    let _response = user.send(&Add { a: 1, b: 2 }).unwrap();

    queue.deliver();

    let pending = Rc::clone(&requests);

    calculator.subscribe::<provider::Log>(move |_, _| {
        let (_, responder) = pending.borrow_mut().take().unwrap();

        assert!(responder.is_complete());
        responder.respond(3);
    });
    user.send(&CalculatorFixture::create_log("first")).unwrap();
    user.close(ErrorCode::Denial);
    queue.step();
    assert!(requests.borrow().is_none());
    assert!(
        queue
            .queued_slices()
            .iter()
            .flat_map(|slice| &slice.frames)
            .all(|frame| !matches!(frame, Frame::ResponseEnd { .. }))
    );
}

#[test]
fn should_dispatch_notifications_before_remote_close() {
    let records = Rc::new(RefCell::new(Vec::new()));
    let (user, calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
        Logger(Rc::clone(&records)).attach(provider);
    });

    let events = Rc::clone(&records);

    calculator.subscribe_close(move |event| {
        events.borrow_mut().push(format!("{:?}", event.reason()));
    });
    user.send(&CalculatorFixture::create_log("first")).unwrap();
    user.close(ErrorCode::Denial);
    queue.deliver();
    assert_eq!(*records.borrow(), ["first", "Denial"]);
}

#[test]
fn should_run_routers_in_order_passing_on_what_they_do_not_handle() {
    let log_records = Rc::new(RefCell::new(Vec::new()));
    let (user, _calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
        Logger(Rc::clone(&log_records)).attach(provider);
        Adder.attach(provider);
    });

    user.send(&CalculatorFixture::create_log("adding"))
        .expect("the log notification is sent");

    let add_response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");
    let divide_response = user
        .send(&Divide {
            dividend: 1,
            divisor: 1,
            precision: None,
        })
        .expect("the request is sent");

    queue.deliver();
    assert_eq!(*log_records.borrow(), ["adding"]);
    assert_eq!(Executor::poll_ready_output(add_response), Ok(3));
    assert_eq!(
        Executor::poll_ready_output(divide_response),
        Err(Error::Rejection(ErrorCode::UnhandledMessage))
    );
}

#[test]
fn should_cancel_queued_request_on_response_drop() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let request_slot = CalculatorFixture::store_add_requests(&calculator);
    let reply = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    drop(reply);
    queue.deliver();
    assert!(request_slot.borrow().is_none());
}

#[test]
fn should_take_a_burst_of_messages_its_default_limits_allow() {
    const BURST: i64 = 8192;
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let (requests, record) = Recorder::create();

    calculator.handle(move |add: provider::Add, response, _next| record((add, response)));

    let sums: Vec<_> = (0..BURST)
        .map(|a| user.send(&Add { a, b: 1 }).expect("the request is sent"))
        .collect();

    queue.deliver();
    assert_eq!(requests.borrow().len(), 8192);
    for (add, response) in requests.borrow_mut().drain(..) {
        response.respond(add.a + add.b);
    }

    queue.deliver();

    let sums: Vec<_> = sums.into_iter().map(Executor::poll_ready_output).collect();

    assert_eq!(sums, (1..=BURST).map(Ok).collect::<Vec<_>>());
}

#[test]
fn should_hand_a_notification_to_its_handlers_borrowing_what_it_came_in() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.deliver();

    let (records, record) = Recorder::create();

    user.subscribe::<Progress>(move |progress, next| {
        record(progress.clone().into_owned());
        next.call(progress);
    });

    let progress = provider::Progress {
        phase: provider::Phase::Active,
        done_share: Some(0.5),
        steps: vec![provider::Step {
            name: "divide".to_owned(),
            result: Some(provider::Quotient::WithRemainder {
                value: 2,
                remainder: 1,
            }),
            duration: Some(3),
        }]
        .into(),
        counts: [("lines".to_owned(), 3)].into_iter().collect(),
        note: Some(Some("almost".into())),
        eta: Some(2.5),
    };

    calculator
        .send(&progress)
        .expect("the progress notification is sent");
    queue.deliver();
    assert_eq!(
        *records.borrow(),
        [BinaryCodec::convert_peer_value::<Progress<'static>>(
            &progress
        )]
    );
}

#[test]
fn should_take_a_burst_past_what_it_responds_to_at_once_when_its_handlers_keep_up() {
    const BURST: i64 = 10_000;
    let (user, _calculator, queue) = Memory::configure_pair::<User, Calculator>(|provider| {
        Adder.attach(provider);
    });

    let sums: Vec<_> = (0..BURST)
        .map(|a| user.send(&Add { a, b: 1 }).expect("the request is sent"))
        .collect();

    queue.deliver();

    let sums: Vec<_> = sums.into_iter().map(Executor::poll_ready_output).collect();

    assert_eq!(sums, (1..=BURST).map(Ok).collect::<Vec<_>>());
}

#[test]
fn should_deliver_a_response_after_two_thousand_earlier_notifications() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let (records, record) = Recorder::create();

    user.subscribe::<Progress>(move |_, _next| record(()));

    let mut response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.take();
    CalculatorFixture::post_frames(
        &queue,
        CalculatorFixture::create_notification_sequence(
            2000,
            Frame::ResponseEnd {
                id: 0,
                body: BinaryCodec::encode_bytes(&3_i64),
            },
        ),
    );
    queue.step();

    assert!(Executor::poll(&mut response).is_pending());
    assert_eq!(records.borrow().len(), 0);
    queue.run_tasks();
    assert_eq!(records.borrow().len(), 2000);
    assert_eq!(Executor::poll_ready_output(response), Ok(3));
}

#[test]
fn should_keep_response_order_when_notification_handlers_exceed_a_cycle() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let (records, record) = Recorder::create();

    user.subscribe::<Progress>({
        let queue = queue.clone();

        move |_, _next| {
            queue.advance(Duration::from_millis(2));
            record(());
        }
    });

    let mut response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.take();
    CalculatorFixture::post_frames(
        &queue,
        CalculatorFixture::create_notification_sequence(
            2000,
            Frame::ResponseEnd {
                id: 0,
                body: BinaryCodec::encode_bytes(&3_i64),
            },
        ),
    );
    queue.step();
    queue.run_task();

    assert_eq!(records.borrow().len(), 1);
    assert!(Executor::poll(&mut response).is_pending());
    queue.run_tasks();
    assert_eq!(records.borrow().len(), 2000);
    assert_eq!(Executor::poll_ready_output(response), Ok(3));
}

#[test]
fn should_deliver_an_unqueued_response_in_the_same_read() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.take();
    CalculatorFixture::post_frames(
        &queue,
        vec![Frame::ResponseEnd {
            id: 0,
            body: BinaryCodec::encode_bytes(&3_i64),
        }],
    );
    queue.step();

    assert_eq!(Executor::poll_ready_output(response), Ok(3));
}

#[test]
fn should_neither_time_out_nor_cancel_a_received_response_waiting_for_earlier_work() {
    let (user, _calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let (records, record) = Recorder::create();

    user.subscribe::<Progress>(move |_, _next| record(()));

    let mut response = user.send(&Add { a: 1, b: 2 }).expect("the request is sent");

    queue.take();
    CalculatorFixture::post_frames(
        &queue,
        CalculatorFixture::create_notification_sequence(
            1025,
            Frame::ResponseEnd {
                id: 0,
                body: BinaryCodec::encode_bytes(&3_i64),
            },
        ),
    );
    queue.step();
    assert!(Executor::poll(&mut response).is_pending());
    queue.advance(Duration::from_secs(2));
    assert!(Executor::poll(&mut response).is_pending());

    drop(response);
    queue.run_tasks();

    assert_eq!(records.borrow().len(), 1025);
    assert!(
        queue
            .queued_slices()
            .iter()
            .flat_map(|slice| &slice.frames)
            .all(|frame| !matches!(frame, Frame::Cancel { .. }))
    );
}
