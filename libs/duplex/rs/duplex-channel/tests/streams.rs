use std::cell::RefCell;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use duplex_channel::ChannelOptions;
use duplex_core::{Capabilities, ConnectionId, ErrorCode, Message as _, Protocol, Role};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{
    Calculation, Calculator, Count, Phase, Progress, Sum,
};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder, TaskQueue};
use duplex_transport::Error;

use crate::support::lifecycle::{
    CallbackWaker, LifecycleDriver, MAX_BUFFERED_BYTES, ReentrantCodec,
};
use crate::support::streams::{StreamFixture, WINDOW};
use crate::support::validation::ValidationFixture;
use crate::support::{CONNECTION, CalculatorFixture};

#[test]
fn should_stream_a_response_its_start_items_and_end() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: 3 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );

    let items: Vec<_> = (0..3)
        .map(|_| Executor::poll_ready_output(stream.next()))
        .collect();

    assert_eq!(items, [Some(Ok(1)), Some(Ok(2)), Some(Ok(3))]);
    assert_eq!(Executor::poll_ready_output(stream.end()), Ok(6));
}

#[test]
fn should_send_no_more_items_than_the_receiver_takes() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, send_records) = StreamFixture::create_send_recorder(&calculator);
    let item_count = WINDOW * 4;
    let mut stream = user
        .send(&calculator_client::Count { to: item_count })
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let initial_send_count = send_records.borrow().len();
    let half = WINDOW / 2;

    for _ in 0..half {
        Executor::poll_ready_output(stream.next());
    }

    tasks.run(&queue);
    assert_eq!(initial_send_count, WINDOW as usize);
    assert_eq!(send_records.borrow().len(), (WINDOW + half) as usize);
}

#[test]
fn should_stop_a_handler_whose_stream_is_dropped() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, send_records) = StreamFixture::create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: WINDOW * 4 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    Executor::poll_ready_output(stream.next());
    drop(stream);
    tasks.run(&queue);
    assert_eq!(
        send_records.borrow().last(),
        Some(&Err(Error::Rejection(ErrorCode::Cancellation)))
    );
}

#[test]
fn should_respond_to_what_a_message_streams_after_it() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(Executor::poll_ready_output(terms.send(&4)), Ok(()));
    tasks.run(&queue);
    for term in [5, 6] {
        assert_eq!(Executor::poll_ready_output(terms.send(&term)), Ok(()));
    }

    Executor::poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);
    assert_eq!(Executor::poll_ready_output(sum), Ok(15));
}

#[test]
fn should_send_all_items_of_a_response_as_the_receiver_takes_them() {
    let (user, calculator, queue) = StreamFixture::create_pair();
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
        while let Poll::Ready(Some(item)) = Executor::poll(&mut pin!(stream.next())) {
            items.push(item.expect("each response item is readable"));
        }
    }

    tasks.run(&queue);

    assert_eq!(items, (1..=item_count).collect::<Vec<_>>());
    assert_eq!(
        Executor::poll_ready_output(stream.end()),
        Ok((1..=u64::from(item_count)).sum())
    );
}

#[test]
fn should_send_all_items_a_message_streams_after_it() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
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

    assert_eq!(Executor::poll_ready_output(sum), Ok(count));
}

#[test]
fn should_stop_response_items_when_the_iterator_ends_the_exchange() {
    for reconnect in [false, true] {
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
        let calculator = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let driver = transport.driver();
        let (responders, record) = Recorder::create();
        let request = Frame::Message {
            type_id: Count::ID,
            id: Some(0),
            body: BinaryCodec::encode_bytes(&Count { to: 2 }),
        };

        calculator.handle(move |_: Count, responder, _next| record(responder));
        LifecycleDriver::drain_tasks(&clock);
        driver.open_calculator(1);
        driver.receive_calculator(1, request.clone());
        driver.receive_calculator(1, Frame::ResponseCredit { id: 0, count: 1 });
        LifecycleDriver::drain_tasks(&clock);

        let mut writer = responders.borrow_mut().pop().unwrap().start(Phase::Active);
        let items = (1..=2).inspect(|&item| {
            if item == 2 {
                if reconnect {
                    driver.receive_calculator(
                        1,
                        Frame::Close {
                            reason: ErrorCode::Denial.into(),
                        },
                    );
                    driver.open_calculator(2);
                } else {
                    driver.receive_calculator(1, Frame::Cancel { id: 0 });
                }

                driver.receive_calculator(1, request.clone());
                LifecycleDriver::drain_tasks(&clock);
                frames.borrow_mut().clear();
            }
        });
        let result = Executor::poll_ready_output(writer.send_all(items));

        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(calculator.connection(), Some(ConnectionId::FIRST));
        assert_eq!(responders.borrow().len(), 1);
        assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());

        let error = if reconnect {
            Error::ChannelEnd(ErrorCode::Denial)
        } else {
            Error::Rejection(ErrorCode::Cancellation)
        };

        assert_eq!(result, Err(error));
        assert!(!responders.borrow()[0].is_complete());
    }
}

#[test]
fn should_not_commit_an_individual_response_item_cancelled_during_encoding() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let calculator = duplex_provider::Provider::<Calculator, _, ReentrantCodec>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();
    let (responders, record) = Recorder::create();

    calculator.handle(move |_: Count, responder, _next| record(responder));
    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    driver.receive_calculator(
        1,
        Frame::Message {
            type_id: Count::ID,
            id: Some(0),
            body: BinaryCodec::encode_bytes(&Count { to: 2 }),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    let mut writer = responders.borrow_mut().pop().unwrap().start(Phase::Active);

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    ReentrantCodec::with_encode_hook({
        let transport = transport.clone();

        move || {
            transport
                .driver()
                .receive_calculator(1, Frame::Cancel { id: 0 });
        }
    });

    driver.set_pressure(MAX_BUFFERED_BYTES);
    assert!(Executor::poll(&mut pin!(writer.send(1))).is_pending());
    driver.set_pressure(0);
    driver.transport().resume_writes();

    // Dropping the blocked send left its credit and the codec hook for the next one.
    let cancelled = Err(Error::Rejection(ErrorCode::Cancellation));

    assert_eq!(Executor::poll_ready_output(writer.send(2)), cancelled);
    assert_eq!(Executor::poll_ready_output(writer.send(3)), cancelled);
    LifecycleDriver::drain_tasks(&clock);
    assert!(
        matches!(&frames.borrow()[..], [(1, Frame::Failure { id: 0, code, .. })] if *code == u32::from(ErrorCode::Cancellation)),
        "{:?}",
        frames.borrow()
    );
}

#[test]
fn should_reject_once_when_a_credit_waker_ends_the_response() {
    thread_local! {
        static FINISH: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::default();
    }

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let calculator = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let (responders, record) = Recorder::create();
    let driver = transport.driver();

    calculator.handle(move |_: Count, responder, _next| record(responder));
    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    driver.receive_calculator(
        1,
        Frame::Message {
            type_id: Count::ID,
            id: Some(0),
            body: BinaryCodec::encode_bytes(&Count { to: 2 }),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    let mut writer = responders.borrow_mut().pop().unwrap().start(Phase::Active);
    let waker = CallbackWaker::create(|| FINISH.with(|slot| slot.take().unwrap()()));

    Executor::poll_ready_output(writer.send(1)).unwrap();
    assert!(
        pin!(writer.send(2))
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    FINISH.with(|slot| slot.replace(Some(Box::new(move || writer.end(99)))));
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.receive_calculator(1, Frame::Cancel { id: 0 });
    LifecycleDriver::drain_tasks(&clock);
    assert!(FINISH.with(|slot| slot.borrow().is_none()));
    assert!(
        matches!(&frames.borrow()[..], [(1, Frame::Failure { id: 0, code, .. })] if *code == u32::from(ErrorCode::Cancellation)),
        "{:?}",
        frames.borrow()
    );
}

#[test]
fn should_cancel_only_unsettled_requests_when_capacity_returns() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let first = user.send(&calculator_client::Add { a: 1, b: 2 }).unwrap();
    let second = user.send(&calculator_client::Add { a: 3, b: 4 }).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.set_pressure(MAX_BUFFERED_BYTES);
    drop(first);
    drop(second);
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![Frame::ResponseEnd {
            id: 0,
            body: BinaryCodec::encode_bytes(&3_i64),
        }],
    );
    LifecycleDriver::drain_tasks(&clock);
    assert!(frames.borrow().is_empty());
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(&*frames.borrow(), &[(1, Frame::Cancel { id: 1 })]);
}

#[test]
fn should_stop_a_stream_when_the_capacity_check_settles_its_request() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (mut writer, reply) = user.send(&calculator_client::Sum {}).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    driver.set_pressure(MAX_BUFFERED_BYTES);
    driver.on_capacity({
        let transport = transport.clone();

        move || {
            transport.driver().receive_slice(
                Calculation::CHANNEL_ID,
                Role::Provider,
                1,
                vec![Frame::ResponseEnd {
                    id: 0,
                    body: BinaryCodec::encode_bytes(&0_i64),
                }],
            );
        }
    });

    let mut send = pin!(writer.send(&1));
    let result = Executor::poll(&mut send);

    assert_eq!(Executor::poll_ready_output(reply), Ok(0));
    assert_eq!(
        result,
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ClosedChannel)))
    );
}

#[test]
fn should_skip_a_handler_if_the_initial_credit_check_cancels_the_request() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let calculator = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();
    let (requests, record) = Recorder::create();
    let request = Frame::Message {
        type_id: Sum::ID,
        id: Some(0),
        body: BinaryCodec::encode_bytes(&Sum {}),
    };

    calculator.handle(move |_: Sum, stream, _next| record(stream));
    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.on_capacity({
        let transport = transport.clone();

        // The dispatch queue checks capacity before the initial credit write does.
        move || {
            let peer = transport.clone();

            transport.driver().on_capacity(move || {
                peer.driver().receive_calculator(1, Frame::Cancel { id: 0 });
            });
        }
    });
    driver.receive_calculator(1, request.clone());
    LifecycleDriver::drain_tasks(&clock);

    assert!(
        matches!(&frames.borrow()[..], [(1, Frame::Failure { id: 0, code, .. })] if *code == ErrorCode::Cancellation as u32),
        "{:?}",
        frames.borrow()
    );
    assert!(requests.borrow().is_empty());
    driver.receive_calculator(1, request);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(requests.borrow().len(), 1);
}

#[test]
fn should_skip_response_credit_when_the_capacity_check_ends_the_stream() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user = duplex_client::Client::<User, _>::new(
        &transport,
        ChannelOptions {
            stream_window: Some(2),
            ..ChannelOptions::without_health_checks()
        },
    )
    .connect()
    .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let mut stream = user.send(&calculator_client::Count { to: 2 }).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![
            Frame::ResponseStart {
                id: 0,
                body: BinaryCodec::encode_bytes(&Phase::Active),
            },
            Frame::ResponseItem {
                id: 0,
                body: BinaryCodec::encode_bytes(&1_u32),
            },
        ],
    );
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );
    driver.on_capacity({
        let transport = transport.clone();

        move || {
            transport.driver().receive_slice(
                Calculation::CHANNEL_ID,
                Role::Provider,
                1,
                vec![Frame::Failure {
                    id: 0,
                    code: ErrorCode::Cancellation as u32,
                    body: vec![],
                }],
            );
        }
    });

    assert_eq!(Executor::poll_ready_output(stream.next()), Some(Ok(1)));
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        Executor::poll_ready_output(stream.next()),
        Some(Err(Error::Rejection(ErrorCode::Cancellation)))
    );
    assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());
}

#[test]
fn should_stop_cancellation_when_the_credit_waker_settles_the_request() {
    thread_local! {
        static REPLY: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::default();
    }

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (mut writer, reply) = user.send(&calculator_client::Sum {}).unwrap();
    let waker = CallbackWaker::create(|| REPLY.with(|slot| slot.take().unwrap()()));

    Executor::poll_ready_output(writer.send(&1)).unwrap();

    let mut second = pin!(writer.send(&2));

    assert!(
        second
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    REPLY.with(|slot| {
        let transport = transport.clone();

        slot.replace(Some(Box::new(move || {
            transport.driver().receive_slice(
                Calculation::CHANNEL_ID,
                Role::Provider,
                1,
                vec![Frame::ResponseEnd {
                    id: 0,
                    body: BinaryCodec::encode_bytes(&1_i64),
                }],
            );
        })));
    });
    drop(reply);
    LifecycleDriver::drain_tasks(&clock);
    assert!(REPLY.with(|slot| slot.borrow().is_none()));
    assert!(Executor::poll_ready_output(second).is_err());
    assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());
}

#[test]
fn should_stop_cancellation_when_the_capacity_check_receives_close() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();
    let progress = Frame::Message {
        type_id: Progress::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&ValidationFixture::create_progress(Vec::new())),
    };

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let reply = user.send(&calculator_client::Add { a: 1, b: 2 }).unwrap();

    user.subscribe::<calculator_client::Progress>({
        let transport = transport.clone();
        let progress = progress.clone();
        let reply = RefCell::new(Some(reply));

        move |_, _next| {
            let Some(reply) = reply.take() else {
                return;
            };
            let peer = transport.clone();
            let progress = progress.clone();

            transport.driver().on_capacity(move || {
                peer.driver().receive_slice(
                    Calculation::CHANNEL_ID,
                    Role::Provider,
                    1,
                    vec![
                        progress,
                        Frame::Close {
                            reason: ErrorCode::Denial.into(),
                        },
                    ],
                );
            });
            drop(reply);
        }
    });
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.receive_slice(Calculation::CHANNEL_ID, Role::Provider, 1, vec![progress]);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(user.close_reason(), Some(ErrorCode::Denial));
    assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());
}

#[test]
fn should_stop_message_items_before_dispatching_a_peer_close() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();
    let progress = Frame::Message {
        type_id: Progress::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&ValidationFixture::create_progress(Vec::new())),
    };

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (writer, reply) = user.send(&calculator_client::Sum {}).unwrap();
    let (results, record) = Recorder::create();

    user.subscribe::<calculator_client::Progress>({
        let transport = transport.clone();
        let progress = progress.clone();
        let writer = RefCell::new(Some(writer));

        move |_, _next| {
            let Some(mut writer) = writer.take() else {
                return;
            };
            let items = (1..=2).inspect(|&item| {
                if item == 2 {
                    transport.driver().receive_slice(
                        Calculation::CHANNEL_ID,
                        Role::Provider,
                        1,
                        vec![
                            progress.clone(),
                            Frame::Close {
                                reason: ErrorCode::Denial.into(),
                            },
                        ],
                    );
                }
            });

            record(Executor::poll_ready_output(writer.send_all(items)));
        }
    });
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![Frame::MessageCredit { id: 0, count: 1 }, progress],
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        &*results.borrow(),
        &[Err(Error::ChannelEnd(ErrorCode::Denial))]
    );
    assert_eq!(
        Executor::poll_ready_output(reply),
        Err(Error::ChannelEnd(ErrorCode::Denial))
    );
    assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());
}

#[test]
fn should_check_capacity_after_the_iterator_yields_an_item() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user = duplex_client::Client::<User, _, ReentrantCodec>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (mut writer, _reply) = user.send(&calculator_client::Sum {}).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![Frame::MessageCredit { id: 0, count: 1 }],
    );

    let encodings = Rc::new(std::cell::Cell::new(0));
    let items = (1..=2).inspect(|&item| {
        if item == 2 {
            driver.set_pressure(MAX_BUFFERED_BYTES);

            let encodings = Rc::clone(&encodings);

            ReentrantCodec::with_encode_hook(move || encodings.set(encodings.get() + 1));
        }
    });
    let result = Executor::poll_ready_output(writer.send_all(items));

    ReentrantCodec::clear_encode_hook();
    assert_eq!(encodings.get(), 0);
    assert_eq!(result, Err(Error::Rejection(ErrorCode::Overload)));
    driver.set_pressure(0);
    driver.transport().resume_writes();
    assert_eq!(
        Executor::poll_ready_output(writer.send(&3)),
        Err(Error::Rejection(ErrorCode::Cancellation))
    );
}

#[test]
fn should_stop_message_items_when_the_iterator_completes_the_request() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.acknowledge_calculator(Calculation::VERSION.minor);

    let (mut writer, reply) = user.send(&calculator_client::Sum {}).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Provider,
        1,
        vec![Frame::MessageCredit { id: 0, count: 1 }],
    );

    let items = (1..=2).inspect(|&item| {
        if item == 2 {
            driver.receive_slice(
                Calculation::CHANNEL_ID,
                Role::Provider,
                1,
                vec![Frame::ResponseEnd {
                    id: 0,
                    body: BinaryCodec::encode_bytes(&1_i64),
                }],
            );
            LifecycleDriver::drain_tasks(&clock);
            frames.borrow_mut().clear();
        }
    });
    let result = Executor::poll_ready_output(writer.send_all(items));

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(Executor::poll_ready_output(reply), Ok(1));
    assert!(frames.borrow().is_empty(), "{:?}", frames.borrow());
    assert_eq!(result, Err(Error::ChannelEnd(ErrorCode::ClosedChannel)));
}

#[test]
fn should_await_credit_before_the_receiver_takes_more() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(Executor::poll_ready_output(terms.send(&1)), Ok(()));

    let initial_credit_wait = Executor::poll(&mut pin!(terms.send(&1))).is_pending();

    tasks.run(&queue);
    for _ in 1..WINDOW {
        assert_eq!(Executor::poll_ready_output(terms.send(&1)), Ok(()));
    }

    let credit_wait = Executor::poll(&mut pin!(terms.send(&1))).is_pending();

    tasks.run(&queue);

    let send_ready = Executor::poll(&mut pin!(terms.send(&1))).is_ready();

    Executor::poll_ready_output(terms.finish()).expect("the outgoing stream is finished");
    tasks.run(&queue);
    assert!(initial_credit_wait);
    assert!(credit_wait);
    assert!(send_ready);
    assert_eq!(Executor::poll_ready_output(sum), Ok(i64::from(WINDOW) + 1));
}

#[test]
fn should_fail_a_stream_whose_connection_ends() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
    let mut stream = user
        .send(&calculator_client::Count { to: WINDOW * 4 })
        .expect("the stream request is send_records");

    tasks.run(&queue);
    calculator.close(ErrorCode::ClosedChannel);
    tasks.run(&queue);
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );

    let items: Vec<_> = std::iter::from_fn(|| Executor::poll_ready_output(stream.next())).collect();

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
    let (user, calculator, queue) = StreamFixture::create_pair();
    let _responders = StreamFixture::store_sum_exchanges(&calculator);
    let (terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();
    drop(terms);
    assert_eq!(
        Executor::poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::Cancellation))
    );
}

#[test]
fn should_fail_the_response_of_a_queued_message_whose_stream_is_dropped() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let responders = StreamFixture::store_sum_exchanges(&calculator);
    let (terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    drop(terms);
    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::Cancellation))
    );
    assert!(responders.borrow().is_empty());
}

#[test]
fn should_leave_a_newer_message_alone_when_the_stream_of_a_settled_one_is_dropped() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let responders = StreamFixture::store_sum_exchanges(&calculator);
    let (mut first_terms, first) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();

    let (_, responder) = responders.borrow_mut().remove(0);

    responder.respond(1);
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(first), Ok(1));

    let (_second_terms, second) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    queue.deliver();

    let send_result = Executor::poll_ready_output(first_terms.send(&5));

    drop(first_terms);
    queue.deliver();

    let (mut second_stream, responder) = responders.borrow_mut().remove(0);

    assert!(send_result.is_err());
    assert!(!responder.is_complete());
    assert!(Executor::poll(&mut pin!(second_stream.next())).is_pending());
    responder.respond(2);
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(second), Ok(2));
}

#[test]
fn should_ask_nothing_of_a_newer_response_while_reading_a_settled_one() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, send_records) = StreamFixture::create_send_recorder(&calculator);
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
        Executor::poll_ready_output(first.start()),
        Ok(calculator_client::Phase::Active)
    );
    while Executor::poll_ready_output(first.next()).is_some() {}

    tasks.run(&queue);
    assert_eq!(initial_send_count, WINDOW as usize * 2);
    assert_eq!(send_records.borrow().len(), initial_send_count);
}

#[test]
fn should_grant_nothing_to_a_newer_stream_while_reading_a_settled_one() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let responders = StreamFixture::store_sum_exchanges(&calculator);
    let (mut first_terms, first) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(Executor::poll_ready_output(first_terms.send(&1)), Ok(()));
    queue.deliver();
    for _ in 1..WINDOW {
        assert_eq!(Executor::poll_ready_output(first_terms.send(&1)), Ok(()));
    }

    queue.deliver();

    let (mut first_stream, responder) = responders.borrow_mut().remove(0);

    responder.respond(0);
    queue.deliver();
    assert_eq!(Executor::poll_ready_output(first), Ok(0));

    let (mut second_terms, _second) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    assert_eq!(Executor::poll_ready_output(second_terms.send(&1)), Ok(()));
    queue.deliver();
    for _ in 1..WINDOW {
        assert_eq!(Executor::poll_ready_output(second_terms.send(&1)), Ok(()));
    }

    queue.deliver();
    for _ in 0..WINDOW {
        assert_eq!(
            Executor::poll_ready_output(first_stream.next()),
            Some(Ok(1))
        );
    }

    queue.deliver();
    assert!(Executor::poll(&mut pin!(second_terms.send(&1))).is_pending());
}

#[test]
fn should_reject_a_message_an_item_of_whose_stream_cannot_be_read() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
    let (_terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the stream request is send_records");

    tasks.run(&queue);

    let unreadable = CalculatorFixture::create_batch(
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
        Executor::poll_ready_output(sum),
        Err(Error::Rejection(ErrorCode::MalformedMessage))
    );
}

#[test]
fn should_end_the_stream_of_a_queued_message_once_it_is_sent() {
    let (user, calculator, queue) = Memory::create_pair::<User, Calculator>();
    let (tasks, _send_records) = StreamFixture::create_send_recorder(&calculator);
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
    assert_eq!(Executor::poll_ready_output(sum), Ok(0));
}

#[test]
fn should_refresh_the_deadline_on_each_individual_response_item() {
    use std::time::Duration;

    let (user, calculator, queue) = StreamFixture::create_pair();
    let (responders, record) = Recorder::create();

    calculator.handle(move |_: Count, responder, _next| record(responder));

    let mut stream = user.send(&calculator_client::Count { to: 3 }).unwrap();

    queue.deliver();

    let mut writer = responders.borrow_mut().pop().unwrap().start(Phase::Active);

    queue.deliver();
    Executor::poll_ready_output(stream.start()).unwrap();

    for item in 1..=2 {
        queue.advance(Duration::from_millis(750));
        Executor::poll_ready_output(writer.send(item)).unwrap();
        queue.deliver();
        assert_eq!(Executor::poll_ready_output(stream.next()), Some(Ok(item)));
    }

    queue.advance(Duration::from_millis(999));
    queue.deliver();
    assert!(!writer.is_complete());
    queue.advance(Duration::from_millis(1));
    queue.deliver();
    assert!(writer.is_complete());
    assert_eq!(
        Executor::poll_ready_output(stream.next()),
        Some(Err(Error::Rejection(ErrorCode::Timeout)))
    );
}

#[test]
fn should_reject_a_message_whose_handler_takes_longer_than_its_timeout() {
    let (user, calculator, queue) = StreamFixture::create_pair();
    let (responders, record) = Recorder::create();

    calculator.handle(move |_: Count, responder, _next| record(responder));

    let mut stream = user
        .send(&calculator_client::Count { to: 3 })
        .expect("the stream request is send_records");

    queue.deliver();

    queue.advance(std::time::Duration::from_secs(1));
    queue.deliver();

    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Err(Error::Rejection(ErrorCode::Timeout))
    );
    assert!(responders.borrow()[0].is_complete());
}

#[test]
fn should_deliver_response_stream_items_after_earlier_notifications() {
    let (user, _calculator, queue) = StreamFixture::create_pair();
    let (records, record) = Recorder::create();

    user.subscribe::<calculator_client::Progress>(move |_, _next| record(()));

    let mut stream = user
        .send(&calculator_client::Count { to: 1 })
        .expect("the stream request is send_records");

    queue.take();

    let notification = ValidationFixture::create_progress(Vec::new());
    let mut frames: Vec<_> = (0..1025)
        .map(|_| Frame::Message {
            type_id: Progress::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&notification),
        })
        .collect();

    frames.extend([
        Frame::ResponseStart {
            id: 0,
            body: BinaryCodec::encode_bytes(&Phase::Active),
        },
        Frame::ResponseItem {
            id: 0,
            body: BinaryCodec::encode_bytes(&1_u64),
        },
        Frame::ResponseEnd {
            id: 0,
            body: BinaryCodec::encode_bytes(&1_u64),
        },
    ]);
    queue.post(
        Role::Client,
        CalculatorFixture::create_batch(Role::Provider, CONNECTION, frames).encode(),
    );
    queue.step();

    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );
    assert!(Executor::poll(&mut pin!(stream.next())).is_pending());
    queue.run_tasks();
    assert_eq!(records.borrow().len(), 1025);
    assert_eq!(Executor::poll_ready_output(stream.next()), Some(Ok(1)));
    assert_eq!(Executor::poll_ready_output(stream.end()), Ok(1));
}

#[test]
fn should_reject_malformed_packed_item_frames() {
    let cases: [&[u8]; 4] = [
        &[0x12 | 0x80, 0, 0, 0],            // ResponseItems count == 0
        &[0x12 | 0x80, 0, 1, 0, 5, 1, 2],   // truncated item payload
        &[0x12 | 0x80, 0, 1, 0, 1, 42, 99], // trailing unread byte
        &[0x13 | 0x80, 0, 0, 0],            // MessageItems count == 0
    ];

    for slice in cases {
        let mut reader = duplex_transport::frame::FrameReader::new(slice, 0..slice.len());

        assert!(
            matches!(reader.next(), Some(Err(_))),
            "malformed packed slice {slice:?} must fail to decode"
        );
    }
}

#[test]
fn should_coalesce_consecutive_single_items_and_split_at_frame_limit() {
    let options = duplex_channel::ChannelOptions {
        max_message: Some(32),
        ..duplex_channel::ChannelOptions::without_health_checks()
    };
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(options);
    let tasks = TaskQueue::default();

    calculator.handle({
        let tasks = tasks.clone();

        move |count: Count, responder, _next| {
            tasks.spawn(async move {
                let mut items = responder.start(Phase::Active);

                for value in 1..=count.to {
                    if items.send(value).await.is_err() {
                        return;
                    }
                }

                items.end((1..=u64::from(count.to)).sum());
            });
        }
    });

    let mut stream = user
        .send(&calculator_client::Count { to: 30 })
        .expect("the stream request is sent");

    tasks.run(&queue);

    let mut received = Vec::new();

    while let Poll::Ready(Some(item)) = Executor::poll(&mut pin!(stream.next())) {
        received.push(item.expect("every item decodes"));
    }

    assert_eq!(received, (1..=30).collect::<Vec<_>>());
    assert_eq!(Executor::poll_ready_output(stream.end()), Ok(465));
}

#[test]
fn should_pack_across_multibyte_pack_boundary_without_corrupting_lengths() {
    let options = duplex_channel::ChannelOptions {
        max_message: Some(256),
        ..duplex_channel::ChannelOptions::without_health_checks()
    };
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(options);
    let tasks = TaskQueue::default();

    calculator.handle({
        let tasks = tasks.clone();

        move |count: Count, responder, _next| {
            tasks.spawn(async move {
                let mut items = responder.start(Phase::Active);

                for value in 1..=count.to {
                    if items.send(value).await.is_err() {
                        return;
                    }
                }

                items.end((1..=u64::from(count.to)).sum());
            });
        }
    });

    let mut stream = user
        .send(&calculator_client::Count { to: 200 })
        .expect("the stream request is sent");

    tasks.run(&queue);

    let mut received = Vec::new();

    while let Poll::Ready(Some(item)) = Executor::poll(&mut pin!(stream.next())) {
        received.push(item.expect("every item decodes"));
    }

    assert_eq!(received, (1..=200).collect::<Vec<_>>());
    assert_eq!(Executor::poll_ready_output(stream.end()), Ok(20_100));
}
