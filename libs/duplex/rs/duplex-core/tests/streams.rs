use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;

use duplex_core::{Capabilities, Error, ErrorCode, Message as _, Role};
use duplex_test_support::binary::encode_bytes;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{
    Calculation, Calculator, Count, Phase, Progress,
};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::{poll, poll_ready_output};
use duplex_test_support::{Memory, TaskQueue, create_recorder};

use crate::support::streams::{WINDOW, create_pair, create_send_recorder, store_sum_exchanges};
use crate::support::validation::create_progress;
use crate::support::{CONNECTION, create_batch};

#[test]
fn should_stream_a_response_its_start_items_and_end() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: 3 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    assert_eq!(
        poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );

    let items: Vec<_> = (0..3).map(|_| poll_ready_output(stream.next())).collect();

    assert_eq!(items, [Some(Ok(1)), Some(Ok(2)), Some(Ok(3))]);
    assert_eq!(poll_ready_output(stream.end()), Ok(6));
}

#[test]
fn should_send_no_more_items_than_the_receiver_takes() {
    let (user, calculator, queue) = create_pair();
    let (tasks, send_records) = create_send_recorder(&calculator);
    let item_count = WINDOW * 4;
    let mut stream = user
        .send(&calculator_client::Count { to: item_count })
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let initial_send_count = send_records.borrow().len();
    let half = WINDOW / 2;

    for _ in 0..half {
        poll_ready_output(stream.next());
    }

    tasks.run(&queue);
    assert_eq!(initial_send_count, WINDOW as usize);
    assert_eq!(send_records.borrow().len(), (WINDOW + half) as usize);
}

#[test]
fn should_stop_a_handler_whose_stream_is_dropped() {
    let (user, calculator, queue) = create_pair();
    let (tasks, send_records) = create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: WINDOW * 4 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    poll_ready_output(stream.next());
    drop(stream);
    tasks.run(&queue);
    assert_eq!(
        send_records.borrow().last(),
        Some(&Err(Error::Rejection(ErrorCode::Cancellation)))
    );
}

#[test]
fn should_respond_to_what_a_message_streams_after_it() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(poll_ready_output(terms.send(&4)), Ok(()));
    tasks.run(&queue);
    for term in [5, 6] {
        assert_eq!(poll_ready_output(terms.send(&term)), Ok(()));
    }

    poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);
    assert_eq!(poll_ready_output(sum), Ok(15));
}

#[test]
fn should_send_all_items_of_a_response_as_the_receiver_takes_them() {
    let (user, calculator, queue) = create_pair();
    let tasks = TaskQueue::default();

    calculator.handle({
        let tasks = tasks.clone();

        move |count: Count, responder, _next| {
            tasks.spawn(async move {
                let mut items = responder.start(Phase::Active);

                if items.send_all(1..=count.to).await.is_ok() {
                    items.end((1..=u64::from(count.to)).sum());
                }
            });
        }
    });

    let item_count = WINDOW * 3;

    let mut stream = user
        .send(&calculator_client::Count { to: item_count })
        .expect("the stream request is send_records");
    let mut items = Vec::new();

    while items.len() < item_count as usize {
        tasks.run(&queue);
        while let Poll::Ready(Some(item)) = poll(&mut pin!(stream.next())) {
            items.push(item.expect("each response item is readable"));
        }
    }

    tasks.run(&queue);

    assert_eq!(items, (1..=item_count).collect::<Vec<_>>());
    assert_eq!(
        poll_ready_output(stream.end()),
        Ok((1..=u64::from(item_count)).sum())
    );
}

#[test]
fn should_send_all_items_a_message_streams_after_it() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let count = i64::from(WINDOW * 3);
    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    tasks.spawn(async move {
        terms
            .send_all(vec![
                1;
                usize::try_from(count).expect("a few windows of items")
            ])
            .await
            .expect("every term is send_records");
        terms
            .finish()
            .await
            .expect("the outgoing stream is finished");
    });
    tasks.run(&queue);

    assert_eq!(poll_ready_output(sum), Ok(count));
}

#[test]
fn should_wait_for_credit_before_the_receiver_takes_more() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(poll_ready_output(terms.send(&1)), Ok(()));

    let initial_credit_wait = poll(&mut pin!(terms.send(&1))).is_pending();

    tasks.run(&queue);
    for _ in 1..WINDOW {
        assert_eq!(poll_ready_output(terms.send(&1)), Ok(()));
    }

    let credit_wait = poll(&mut pin!(terms.send(&1))).is_pending();

    tasks.run(&queue);

    let send_ready = poll(&mut pin!(terms.send(&1))).is_ready();

    poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);
    assert!(initial_credit_wait);
    assert!(credit_wait);
    assert!(send_ready);
    assert_eq!(poll_ready_output(sum), Ok(i64::from(WINDOW) + 1));
}

#[test]
fn should_fail_a_stream_whose_connection_ends() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: WINDOW * 4 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    calculator.close(ErrorCode::ClosedChannel);
    tasks.run(&queue);
    assert_eq!(
        poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );

    let items: Vec<_> = std::iter::from_fn(|| poll_ready_output(stream.next())).collect();

    assert_eq!(
        items.last(),
        Some(&Err(Error::ChannelEnd(ErrorCode::ClosedChannel)))
    );
    assert_eq!(items.len(), WINDOW as usize + 1);
}

#[test]
fn should_support_a_protocol_whose_client_handles_messages_over_persistent_transports_only() {
    let requires = <Calculation as duplex_core::Protocol>::REQUIRES;
    let one_shot = Capabilities::DUPLEX.without(Capabilities::PERSISTENT);
    let support_results = [Capabilities::DUPLEX, one_shot]
        .map(|capabilities| capabilities.supports(Role::Client, requires));

    assert_eq!(requires, Capabilities::PERSISTENT);
    assert_eq!(support_results, [true, false]);
}

#[test]
fn should_fail_the_response_of_a_message_whose_stream_is_dropped() {
    let (user, calculator, queue) = create_pair();
    let _responders = store_sum_exchanges(&calculator);
    let (terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();
    drop(terms);
    assert_eq!(
        poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::Cancellation))
    );
}

#[test]
fn should_fail_the_response_of_a_queued_message_whose_stream_is_dropped() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let responders = store_sum_exchanges(&calculator);
    let (terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    drop(terms);
    queue.deliver();
    assert_eq!(
        poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::Cancellation))
    );
    assert!(responders.borrow().is_empty());
}

#[test]
fn should_leave_a_newer_message_alone_when_the_stream_of_a_settled_one_is_dropped() {
    let (user, calculator, queue) = create_pair();
    let responders = store_sum_exchanges(&calculator);
    let (mut first_terms, first) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();

    let (_, responder) = responders.borrow_mut().remove(0);

    responder.respond(1);
    queue.deliver();
    assert_eq!(poll_ready_output(first), Ok(1));

    let (_second_terms, second) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();

    let send_result = poll_ready_output(first_terms.send(&5));

    drop(first_terms);
    queue.deliver();

    let (mut second_stream, responder) = responders.borrow_mut().remove(0);

    assert!(send_result.is_err());
    assert!(!responder.is_complete());
    assert!(poll(&mut pin!(second_stream.next())).is_pending());
    responder.respond(2);
    queue.deliver();
    assert_eq!(poll_ready_output(second), Ok(2));
}

#[test]
fn should_ask_nothing_of_a_newer_response_while_reading_a_settled_one() {
    let (user, calculator, queue) = create_pair();
    let (tasks, send_records) = create_send_recorder(&calculator);
    let mut first = user
        .send(&calculator_client::Count { to: WINDOW })
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let _second = user
        .send(&calculator_client::Count { to: WINDOW * 2 })
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let initial_send_count = send_records.borrow().len();

    assert_eq!(
        poll_ready_output(first.start()),
        Ok(calculator_client::Phase::Active)
    );
    while poll_ready_output(first.next()).is_some() {}

    tasks.run(&queue);
    assert_eq!(initial_send_count, WINDOW as usize * 2);
    assert_eq!(send_records.borrow().len(), initial_send_count);
}

#[test]
fn should_grant_nothing_to_a_newer_stream_while_reading_a_settled_one() {
    let (user, calculator, queue) = create_pair();
    let responders = store_sum_exchanges(&calculator);
    let (mut first_terms, first) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(poll_ready_output(first_terms.send(&1)), Ok(()));
    queue.deliver();
    for _ in 1..WINDOW {
        assert_eq!(poll_ready_output(first_terms.send(&1)), Ok(()));
    }

    queue.deliver();

    let (mut first_stream, responder) = responders.borrow_mut().remove(0);

    responder.respond(0);
    queue.deliver();
    assert_eq!(poll_ready_output(first), Ok(0));

    let (mut second_terms, _second) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(poll_ready_output(second_terms.send(&1)), Ok(()));
    queue.deliver();
    for _ in 1..WINDOW {
        assert_eq!(poll_ready_output(second_terms.send(&1)), Ok(()));
    }

    queue.deliver();
    for _ in 0..WINDOW {
        assert_eq!(poll_ready_output(first_stream.next()), Some(Ok(1)));
    }

    queue.deliver();
    assert!(poll(&mut pin!(second_terms.send(&1))).is_pending());
}

#[test]
fn should_reject_a_message_an_item_of_whose_stream_cannot_be_read() {
    let (user, calculator, queue) = create_pair();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let (_terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let unreadable = create_batch(
        Role::Client,
        CONNECTION,
        vec![Frame::MessageItem {
            id: 0,
            body: vec![],
        }],
    );

    queue.post(Role::Provider, unreadable.encode());
    tasks.run(&queue);
    assert_eq!(
        poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::MalformedMessage))
    );
}

#[test]
fn should_end_the_stream_of_a_queued_message_once_it_is_sent() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let (tasks, _send_records) = create_send_recorder(&calculator);
    let (terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");
    let end_result = Rc::new(RefCell::new(None));

    tasks.spawn({
        let end_result = Rc::clone(&end_result);

        async move {
            *end_result.borrow_mut() = Some(terms.finish().await);
        }
    });
    tasks.run(&queue);
    assert_eq!(*end_result.borrow(), Some(Ok(())));
    assert_eq!(poll_ready_output(sum), Ok(0));
}

#[test]
fn should_reject_a_message_whose_handler_takes_longer_than_its_timeout() {
    let (user, calculator, queue) = create_pair();
    let (responders, record) = create_recorder();

    calculator.handle(move |_: Count, responder, _next| record(responder));

    let mut stream = user
        .send(&calculator_client::Count { to: 3 })
        .expect("the stream request is send_records");

    queue.deliver();

    queue.advance(std::time::Duration::from_secs(1));
    queue.deliver();

    assert_eq!(
        poll_ready_output(stream.start()),
        Err(Error::Rejection(ErrorCode::Timeout))
    );
    assert!(responders.borrow()[0].is_complete());
}

#[test]
fn should_deliver_response_stream_items_after_earlier_notifications() {
    let (user, _calculator, queue) = create_pair();
    let (records, record) = create_recorder();

    user.subscribe::<calculator_client::Progress>(move |_, _next| record(()));

    let mut stream = user
        .send(&calculator_client::Count { to: 1 })
        .expect("the stream request is send_records");

    queue.take();

    let notification = create_progress(Vec::new());
    let mut frames: Vec<_> = (0..1025)
        .map(|_| Frame::Message {
            type_id: Progress::ID,
            id: None,
            body: encode_bytes(&notification),
        })
        .collect();

    frames.extend([
        Frame::ResponseStart {
            id: 0,
            body: encode_bytes(&Phase::Active),
        },
        Frame::ResponseItem {
            id: 0,
            body: encode_bytes(&1_u64),
        },
        Frame::ResponseEnd {
            id: 0,
            body: encode_bytes(&1_u64),
        },
    ]);
    queue.post(
        Role::Client,
        create_batch(Role::Provider, CONNECTION, frames).encode(),
    );
    queue.step();

    assert_eq!(
        poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );
    assert!(poll(&mut pin!(stream.next())).is_pending());
    queue.run_tasks();
    assert_eq!(records.borrow().len(), 1025);
    assert_eq!(poll_ready_output(stream.next()), Some(Ok(1)));
    assert_eq!(poll_ready_output(stream.end()), Ok(1));
}
