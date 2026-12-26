use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;

use duplex_channel::ChannelOptions;
use duplex_core::{Message, Role};
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_provider::{Confirm, Log};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;

use crate::support::CalculatorFixture;
use crate::support::fragments::{CrossedChannelContainer, LONG_LOG_LENGTH};
use crate::support::streams::{StreamFixture, WINDOW};
use crate::support::validation::ValidationFixture;

#[test]
fn should_borrow_a_fragmented_request_and_forward_an_owned_request() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let question = format!("{}?", "界".repeat(90_000));
    let expected = question.clone();

    channels
        .user
        .handle_ref::<calculator_client::Confirm>(move |message, response, next| {
            if message.question.ends_with('?') {
                response.respond(message.question == expected);
            } else {
                next.call(message.into_owned(), response);
            }
        })
        .unwrap();
    channels.user.handle(
        |message: calculator_client::Confirm<'static>, response, _| {
            response.respond(message.question == "forward");
        },
    );
    assert!(
        channels
            .user
            .handle_ref::<calculator_client::Confirm>(|_, _, _| panic!("duplicate handler"))
            .is_err()
    );

    let replies = [question, "forward".to_owned()].map(|question| {
        channels
            .calculator
            .send(&Confirm {
                question: question.into(),
            })
            .unwrap()
    });

    channels.queue.deliver();
    for reply in replies {
        assert_eq!(Executor::poll_ready_output(reply), Ok(true));
    }
}

#[test]
fn should_reject_invalid_or_trailing_bytes_before_calling_a_borrowed_handler() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let calls = Rc::new(RefCell::new(Vec::new()));
    let received = Rc::clone(&calls);

    channels
        .user
        .handle_ref::<calculator_client::Confirm>(move |message, response, _| {
            received.borrow_mut().push(message.question.to_owned());
            response.respond(true);
        })
        .unwrap();

    for body in [vec![1, 0xff], vec![1, b'a', 0], vec![1, b'b']] {
        CalculatorFixture::post_frames(
            &channels.queue,
            vec![Frame::Message {
                type_id: Confirm::ID,
                id: Some(0),
                body,
            }],
        );
        channels.queue.deliver();
    }

    assert_eq!(*calls.borrow(), ["b"]);
}

#[test]
fn should_reassemble_consecutive_requests_before_delivering_their_responses() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let questions = ["abc".repeat(90_000), "ü".repeat(65_536), "done".to_owned()];
    let expected = RefCell::new(questions.clone().into_iter());

    channels.user.handle(
        move |request: calculator_client::Confirm<'static>, response, _next| {
            let question = expected
                .borrow_mut()
                .next()
                .expect("a request was expected");

            response.respond(request.question == question);
        },
    );

    let responses = questions.map(|question| {
        channels
            .calculator
            .send(&Confirm {
                question: question.into(),
            })
            .expect("the request is sent")
    });

    channels.queue.deliver();
    for response in responses {
        assert_eq!(Executor::poll_ready_output(response), Ok(true));
    }
}

#[test]
fn should_deliver_a_response_after_a_notification_of_another_channel_still_in_fragments() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let logs = CalculatorFixture::create_log_recorder(&channels.log_calculator);
    let responders = CrossedChannelContainer::store_add_responders(&channels.calculator);
    let mut sum = channels
        .user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .expect("the request is sent");

    channels.queue.deliver();
    channels
        .log_user
        .send(&CalculatorFixture::create_log(&"x".repeat(LONG_LOG_LENGTH)))
        .expect("the log notification is sent");
    responders.borrow_mut().remove(0).respond(3);

    let mut step_count = 0;
    let mut settlement = None;

    while channels.queue.step() {
        step_count += 1;
        if settlement.is_none()
            && let Poll::Ready(outcome) = Executor::poll(&mut sum)
        {
            settlement = Some((outcome, logs.borrow().len()));
        }
    }

    assert!(step_count > 2, "the log goes in fragments");
    assert_eq!(settlement, Some((Ok(3), 1)));
}

#[test]
fn should_handle_a_notification_of_another_channel_after_one_in_fragments_sent_before_it() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let notification_names = Rc::new(RefCell::new(Vec::new()));

    channels.log_calculator.subscribe::<Log>({
        let notification_names = Rc::clone(&notification_names);

        move |_, _next| notification_names.borrow_mut().push("log")
    });
    channels.user.subscribe::<calculator_client::Progress>({
        let notification_names = Rc::clone(&notification_names);

        move |_, _next| notification_names.borrow_mut().push("progress")
    });
    channels
        .log_user
        .send(&CalculatorFixture::create_log(&"x".repeat(LONG_LOG_LENGTH)))
        .expect("the log notification is sent");
    channels
        .calculator
        .send(&ValidationFixture::create_progress(Vec::new()))
        .expect("the progress notification is sent");

    let step_count = channels.queue.deliver();

    assert!(step_count > 2, "the log goes in fragments");
    assert_eq!(*notification_names.borrow(), ["log", "progress"]);
}

#[test]
fn should_keep_reading_while_responses_wait_for_a_notification_in_fragments() {
    const REQUEST_COUNT: i64 = 5000;
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let logs = CalculatorFixture::create_log_recorder(&channels.log_calculator);
    let responders = CrossedChannelContainer::store_add_responders(&channels.calculator);
    let sums: Vec<_> = (0..REQUEST_COUNT)
        .map(|a| {
            channels
                .user
                .send(&calculator_client::Add { a, b: 1 })
                .expect("the request is sent")
        })
        .collect();

    channels.queue.deliver();
    channels
        .log_user
        .send(&CalculatorFixture::create_log(&"x".repeat(LONG_LOG_LENGTH)))
        .expect("the log notification is sent");
    for (a, responder) in responders.borrow_mut().drain(..).enumerate() {
        responder.respond(i64::try_from(a).expect("the sum fits") + 1);
    }

    let mut pauses = Vec::new();

    while channels.queue.step() {
        if logs.borrow().is_empty() {
            pauses.push(channels.queue.is_paused(Role::Client));
        }
    }

    assert!(pauses.len() > 2, "the log goes in fragments");
    assert!(
        pauses[..pauses.len() - 1]
            .iter()
            .all(|is_pause_active| !is_pause_active)
    );
    assert!(!channels.queue.is_paused(Role::Client));

    let sums: Vec<_> = sums
        .into_iter()
        .map(|mut sum| match Executor::poll(&mut sum) {
            Poll::Ready(outcome) => outcome,
            Poll::Pending => panic!("the sum is pending"),
        })
        .collect();

    assert_eq!(logs.borrow().len(), 1);
    assert_eq!(sums, (1..=REQUEST_COUNT).map(Ok).collect::<Vec<_>>());
}

#[test]
fn should_finish_a_stream_whose_items_wait_for_a_notification_in_fragments() {
    let options = ChannelOptions {
        stream_window: Some(WINDOW),
        ..ChannelOptions::default()
    };
    let channels = CrossedChannelContainer::create(options);
    let logs = CalculatorFixture::create_log_recorder(&channels.log_calculator);
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&channels.calculator);
    let item_count = WINDOW * 8;
    let mut stream = channels
        .user
        .send(&calculator_client::Count { to: item_count })
        .expect("the stream request is sent");

    channels.queue.deliver();
    channels
        .log_user
        .send(&CalculatorFixture::create_log(
            &"x".repeat(LONG_LOG_LENGTH * 4),
        ))
        .expect("the log notification is sent");

    let mut consumer = pin!(async {
        let start = stream.start().await;
        let mut items = Vec::new();
        let mut early_item_count = 0;

        while let Some(item) = stream.next().await {
            if logs.borrow().is_empty() {
                early_item_count += 1;
            }

            items.push(item);
        }

        (start, items, early_item_count, stream.end().await)
    });
    let (start, items, early_item_count, end) = loop {
        if let Poll::Ready(output) = Executor::poll(&mut consumer) {
            break output;
        }

        let has_task_completion = tasks.poll();

        assert!(
            channels.queue.step() || has_task_completion,
            "the stream waits for no batch"
        );
    };

    assert_eq!(start, Ok(calculator_client::Phase::Active));
    assert_eq!(early_item_count, 0);
    assert_eq!(items, (1..=item_count).map(Ok).collect::<Vec<_>>());
    assert_eq!(end, Ok((1..=u64::from(item_count)).sum()));
}
