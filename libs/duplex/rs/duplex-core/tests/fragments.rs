use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;

use duplex_core::{ChannelOptions, Role};
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_provider::Log;
use duplex_test_support::future::poll;

use crate::support::fragments::{CrossedChannelContainer, LONG_LOG_LENGTH, store_add_responders};
use crate::support::streams::{WINDOW, create_send_recorder};
use crate::support::validation::create_progress;
use crate::support::{create_log, create_log_recorder};

#[test]
fn should_deliver_a_response_after_a_notification_of_another_channel_still_in_fragments() {
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let logs = create_log_recorder(&channels.log_calculator);
    let responders = store_add_responders(&channels.calculator);
    let mut sum = channels
        .user
        .send(&calculator_client::Add { a: 1, b: 2 })
        .expect("the request is sent");

    channels.queue.deliver();
    channels
        .log_user
        .send(&create_log(&"x".repeat(LONG_LOG_LENGTH)))
        .expect("the log notification is sent");
    responders.borrow_mut().remove(0).respond(3);

    let mut step_count = 0;
    let mut settlement = None;

    while channels.queue.step() {
        step_count += 1;
        if settlement.is_none()
            && let Poll::Ready(outcome) = poll(&mut sum)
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
        .send(&create_log(&"x".repeat(LONG_LOG_LENGTH)))
        .expect("the log notification is sent");
    channels
        .calculator
        .send(&create_progress(Vec::new()))
        .expect("the progress notification is sent");

    let step_count = channels.queue.deliver();

    assert!(step_count > 2, "the log goes in fragments");
    assert_eq!(*notification_names.borrow(), ["log", "progress"]);
}

#[test]
fn should_keep_reading_while_responses_wait_for_a_notification_in_fragments() {
    const REQUEST_COUNT: i64 = 5000;
    let channels = CrossedChannelContainer::create(ChannelOptions::default());
    let logs = create_log_recorder(&channels.log_calculator);
    let responders = store_add_responders(&channels.calculator);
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
        .send(&create_log(&"x".repeat(LONG_LOG_LENGTH)))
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
        .map(|mut sum| match poll(&mut sum) {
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
    let logs = create_log_recorder(&channels.log_calculator);
    let (tasks, _send_records) = create_send_recorder(&channels.calculator);
    let item_count = WINDOW * 8;
    let mut stream = channels
        .user
        .send(&calculator_client::Count { to: item_count })
        .expect("the stream request is sent");

    channels.queue.deliver();
    channels
        .log_user
        .send(&create_log(&"x".repeat(LONG_LOG_LENGTH * 4)))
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
        if let Poll::Ready(output) = poll(&mut consumer) {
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
