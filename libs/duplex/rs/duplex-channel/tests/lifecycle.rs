use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::{
    ConnectionId, ErrorCode, HealthCheck, HealthCheckSetting, Message as _, Protocol, Role,
};
use duplex_provider_strategy::Sender as _;
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{
    Add, Calculation, Calculator, Confirm, Log, Sum,
};
use duplex_test_support::fixtures::tracking_provider::{Event as TrackingEvent, Notice, Tracker};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};
use duplex_transport::{Error, Submission};

use crate::support::CalculatorFixture;
use crate::support::binary::BinaryCheck;
use crate::support::lifecycle::{
    CallbackWaker, LifecycleDriver, MAX_BUFFERED_BYTES, ReentrantCodec,
};
use crate::support::teardown::TeardownFixture;

#[test]
fn should_count_rejection_before_unwind() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();

    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    driver.set_pressure(MAX_BUFFERED_BYTES);

    // Pausing reads also makes the oldest unstarted request eligible for rejection.
    let requests = (0..4097)
        .map(|id| CalculatorFixture::create_add_request(id, 1, 2))
        .collect();

    driver.receive_slice(Calculation::CHANNEL_ID, Role::Client, 1, requests);

    let hub = duplex_transport::Hub::current();

    assert_eq!(hub.incoming_count(), 4097);
    driver.on_capacity({
        let transport = transport.clone();

        move || {
            // Dispatch has observed pressure. The rejection now checks its own write.
            transport.driver().on_capacity(|| panic!("rejection write"));
        }
    });

    let panic =
        catch_unwind(AssertUnwindSafe(|| clock.run_task())).expect_err("rejection must unwind");

    assert_eq!(panic.downcast_ref::<&str>(), Some(&"rejection write"));
    assert_eq!(hub.incoming_count(), 4096);
    driver.transport().handle_disconnect();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(hub.incoming_count(), 0);
}

#[test]
fn should_cancel_an_ack_when_its_capacity_check_closes_the_channel() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let driver = transport.driver();

    driver.set_random_hook({
        let channel = channel.clone();

        move |driver| {
            let channel = channel.clone();

            driver.on_capacity(move || channel.close(ErrorCode::ClosedChannel));

            [0; 16]
        }
    });
    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.close_reason(), Some(ErrorCode::ClosedChannel));
    assert_eq!(channel.connection(), None);
    assert!(
        !frames
            .borrow()
            .iter()
            .any(|(_, frame)| matches!(frame, Frame::Ack { .. }))
    );
}

#[test]
fn should_preserve_preconnection_order_across_capacity_changes() {
    // Let pressure arrive at each driver query, from Open through the last queued send.
    for checks in 0.. {
        let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
        let channel = duplex_provider::Provider::<Tracker, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        for text in ["first", "second"] {
            channel.send(&Notice { text: text.into() }).unwrap();
        }

        let driver = transport.driver();

        driver.stall_after_checks(checks);
        driver.open_tracking(7);
        LifecycleDriver::drain_tasks(&clock);

        let full = driver.is_full();

        driver.set_pressure(0);
        transport.downgrade().resume_writes();
        clock.advance(Duration::from_millis(20));
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(
            driver.message_bodies(),
            ["first", "second"]
                .map(|text| BinaryCodec::encode_bytes(&Notice { text: text.into() })),
            "checks={checks}"
        );
        if !full {
            break;
        }
    }
}

#[test]
fn should_reserve_the_queue_head_during_transcoding() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user = duplex_client::Client::<User, _, ReentrantCodec>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    for text in ["first", "second"] {
        user.send(&CalculatorFixture::create_log(text)).unwrap();
    }

    let nested = Rc::new(RefCell::new(None));

    ReentrantCodec::with_encode_hook({
        let user = user.clone();
        let nested = Rc::clone(&nested);
        let transport = transport.clone();

        move || {
            nested.replace(Some(user.send(&CalculatorFixture::create_log("nested"))));
            transport.driver().set_pressure(MAX_BUFFERED_BYTES);
        }
    });

    let driver = transport.driver();

    driver.acknowledge_calculator(0);
    ReentrantCodec::clear_encode_hook();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        *nested.borrow(),
        Some(Err(Error::Rejection(ErrorCode::Overload)))
    );
    assert_eq!(
        driver.message_bodies(),
        [BinaryCodec::encode_bytes(&CalculatorFixture::create_log(
            "first"
        ))]
    );
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);
    user.send(&CalculatorFixture::create_log("third")).unwrap();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        driver.message_bodies(),
        ["first", "second", "third"]
            .map(|text| BinaryCodec::encode_bytes(&CalculatorFixture::create_log(text)))
    );
}

#[test]
fn should_submit_the_close_frame_once_across_capacity_changes() {
    for checks in 0.. {
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
        let channel = duplex_provider::Provider::<Tracker, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let driver = transport.driver();

        driver.open_tracking(7);
        LifecycleDriver::drain_tasks(&clock);
        frames.borrow_mut().clear();
        driver.stall_after_checks(checks);
        channel.close(ErrorCode::Denial);
        LifecycleDriver::drain_tasks(&clock);

        let full = driver.is_full();

        driver.set_pressure(0);
        transport.downgrade().resume_writes();
        clock.advance(Duration::from_millis(20));
        LifecycleDriver::drain_tasks(&clock);
        assert!(
            matches!(frames.borrow().as_slice(), [(1, Frame::Close {reason})] if *reason == u32::from(ErrorCode::Denial)),
            "checks={checks}: {:?}",
            frames.borrow()
        );
        if !full {
            break;
        }
    }
}

#[test]
fn should_commit_ack_before_activation() {
    for mode in ["normal", "pre-pressure", "mid-pressure"] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel =
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap();

        channel.subscribe_open({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onOpen".to_owned())
        });
        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        if mode == "mid-pressure" {
            let first = Cell::new(true);

            driver.set_random_hook(move |driver| {
                if first.replace(false) {
                    driver.set_pressure(MAX_BUFFERED_BYTES);
                }

                [0; 16]
            });
        }

        if mode == "pre-pressure" {
            driver.set_pressure(MAX_BUFFERED_BYTES);
        }

        driver.open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);

        if mode != "normal" {
            assert_eq!(channel.connection(), None, "mode={mode}");
            assert!(
                !events.borrow().iter().any(|event| event == "onAck"),
                "mode={mode}: {:?}",
                events.borrow()
            );

            driver.open_calculator(7);
            driver.open_calculator(8);
            LifecycleDriver::drain_tasks(&clock);
            assert_eq!(channel.connection(), None, "mode={mode}");

            driver.set_pressure(0);
            transport.downgrade().resume_writes();
            clock.advance(Duration::from_millis(20));
            LifecycleDriver::drain_tasks(&clock);
        }

        assert_eq!(
            channel.connection(),
            Some(ConnectionId::FIRST),
            "mode={mode}"
        );
        assert_eq!(channel.close_reason(), None, "mode={mode}");
        assert_eq!(driver.random_calls(), 1, "mode={mode}");
        assert_eq!(
            *events.borrow(),
            ["onOpen", "Listen", "onAck", "Ack:7:1"],
            "mode={mode}"
        );

        driver.receive_calculator(
            1,
            Frame::Close {
                reason: ErrorCode::Denial.into(),
            },
        );
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.connection(), None, "mode={mode}");
        assert_eq!(channel.close_reason(), None, "mode={mode}");
        assert_eq!(
            *events.borrow(),
            [
                "onOpen",
                "Listen",
                "onAck",
                "Ack:7:1",
                "onClose:Denial",
                "onOpen",
                "Listen"
            ],
            "mode={mode}"
        );
    }
}

#[test]
fn should_cancel_acceptance_on_disconnect() {
    // Disconnect inside Driver::random_bytes.
    {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel =
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap();

        channel.subscribe_open({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onOpen".to_owned())
        });
        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        driver.set_random_hook(|driver| {
            driver.transport().handle_disconnect();

            [0; 16]
        });
        driver.open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);

        assert_eq!(channel.connection(), None);
        assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(
            *events.borrow(),
            ["onOpen", "Listen", "onClose:ConnectionLoss"]
        );
    }

    // Channel closes while a prepared Ack is waiting for capacity.
    {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel =
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap();

        channel.subscribe_open({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onOpen".to_owned())
        });
        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        driver.set_random_hook(|driver| {
            driver.set_pressure(MAX_BUFFERED_BYTES);

            [0; 16]
        });
        driver.open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.connection(), None);

        channel.close(ErrorCode::ClosedChannel);
        driver.set_pressure(0);
        transport.downgrade().resume_writes();
        clock.advance(Duration::from_millis(20));
        LifecycleDriver::drain_tasks(&clock);

        assert_eq!(channel.connection(), None);
        assert_eq!(channel.close_reason(), Some(ErrorCode::ClosedChannel));
        assert_eq!(
            *events.borrow(),
            ["onOpen", "Listen", "onClose:ClosedChannel"]
        );
    }

    // Disconnect synchronously during Ack submission itself (synchronous flush via large Ack).
    {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel =
            duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap();

        channel.subscribe_open({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onOpen".to_owned())
        });
        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        // Pre-fill outbox on a sibling channel just below the 64 KiB flush threshold so committing
        // Ack crosses the threshold and flushes synchronously inside commit_control.
        let sibling =
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_calculator(1);
        LifecycleDriver::drain_tasks(&clock);
        sibling
            .send(&BinaryCheck::create_progress(Some(Some(
                &"x".repeat(65_460),
            ))))
            .unwrap();
        events.borrow_mut().clear();

        let disconnect_on_ack = Rc::new(Cell::new(true));

        driver.set_submit_hook({
            let disconnect_on_ack = Rc::clone(&disconnect_on_ack);

            move |driver, slices| {
                let has_ack = slices
                    .iter()
                    .flat_map(|slice| &slice.frames)
                    .any(|frame| matches!(frame, Frame::Ack { id: 7, .. }));

                if has_ack && disconnect_on_ack.replace(false) {
                    driver.transport().handle_disconnect();
                }

                Submission::Complete
            }
        });

        driver.open_tracking(7);
        assert!(
            !disconnect_on_ack.get(),
            "Ack should flush synchronously inside commit_control"
        );
        LifecycleDriver::drain_tasks(&clock);

        assert_eq!(channel.connection(), None);
        assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(
            !events.borrow().iter().any(|event| event == "onAck"),
            "stale onAck should be suppressed after disconnect in submit: {:?}",
            events.borrow()
        );
        assert!(
            events
                .borrow()
                .iter()
                .any(|event| event == "onClose:ConnectionLoss"),
            "expected onClose:ConnectionLoss in {:?}",
            events.borrow()
        );
    }
}

#[test]
fn should_finish_a_response_before_a_cancel_from_submit() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let sibling = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();
    let (responders, record) = Recorder::create();

    channel.handle(move |_: Add, responder, _next| record(responder));
    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    driver.open_tracking(1);
    driver.receive_calculator(1, CalculatorFixture::create_add_request(0, 1, 2));
    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();

    // The response crosses the synchronous flush threshold.
    sibling
        .send(&Notice {
            text: "x".repeat(65_526).into(),
        })
        .unwrap();
    assert!(frames.borrow().is_empty());
    driver.set_submit_hook(|driver, _| {
        driver.receive_calculator(1, Frame::Cancel { id: 0 });

        Submission::Complete
    });
    responders.borrow_mut().pop().unwrap().respond(3);
    assert!(!frames.borrow().is_empty());
    LifecycleDriver::drain_tasks(&clock);

    let final_frames: Vec<_> = frames
        .borrow()
        .iter()
        .filter_map(|(_, frame)| {
            matches!(frame, Frame::ResponseEnd { .. } | Frame::Failure { .. })
                .then_some(frame.clone())
        })
        .collect();

    assert!(
        matches!(&final_frames[..], [Frame::ResponseEnd { id: 0, .. }]),
        "{final_frames:?}"
    );
}

#[test]
fn should_accept_immediate_reply_during_ack_submission() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let channel =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();
    let (handled, record_handled) = Recorder::create();

    channel.handle(move |add: Add, responder, _next| {
        record_handled(add.a + add.b);
        responder.respond(add.a + add.b);
    });

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);

    // Pre-fill a sibling channel's outbox just below 64 KiB so Ack triggers a synchronous flush in commit_control.
    let sibling =
        duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_tracking(1);
    LifecycleDriver::drain_tasks(&clock);
    sibling
        .send(&Notice {
            text: "x".repeat(65_520).into(),
        })
        .unwrap();

    let replied = Rc::new(Cell::new(false));

    driver.set_submit_hook({
        let replied = Rc::clone(&replied);

        move |driver, slices| {
            let has_ack = slices
                .iter()
                .flat_map(|slice| &slice.frames)
                .any(|frame| matches!(frame, Frame::Ack { id: 7, .. }));

            if has_ack && !replied.replace(true) {
                driver.receive_calculator(1, CalculatorFixture::create_add_request(42, 20, 22));
            }

            Submission::Complete
        }
    });

    driver.open_calculator(7);
    assert!(
        replied.get(),
        "submit hook should observe Ack synchronously inside commit_control"
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(*handled.borrow(), [42]);
    assert!(frames.borrow().iter().any(|(connection, frame)| {
        *connection == 1 && matches!(frame, Frame::ResponseEnd { id: 42, .. })
    }));
}

#[test]
fn should_skip_listen_after_close() {
    // Nested close from subscribe_close on Memory driver.
    for nested in [false, true] {
        let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
        let copy = calculator.clone();

        calculator.subscribe_close(move |_| {
            if nested && copy.close_reason().is_none() {
                copy.close(ErrorCode::ClosedChannel);
            }
        });
        user.close(ErrorCode::Denial);
        queue.step();
        queue.run_tasks();

        let listen_count = queue
            .queued_slices()
            .into_iter()
            .flat_map(|slice| slice.frames)
            .filter(|frame| matches!(frame, Frame::Listen))
            .count();

        if nested {
            assert_eq!(calculator.close_reason(), Some(ErrorCode::ClosedChannel));
            assert_eq!(listen_count, 0);
        } else {
            assert_eq!(calculator.close_reason(), None);
            assert_eq!(listen_count, 1);
        }
    }

    // Reentrant end-close, end-disconnect, end-open, ack-close, and end-close under pressure.
    for (mode, under_pressure) in [
        ("end-close", false),
        ("end-close", true),
        ("end-disconnect", false),
        ("end-open", false),
        ("ack-close", false),
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel = Rc::new(
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap(),
        );

        channel.subscribe_open({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onOpen".to_owned())
        });
        channel.subscribe_ack({
            let events = Rc::clone(&events);
            let weak = Rc::downgrade(&channel);

            move |_| {
                events.borrow_mut().push("onAck".to_owned());
                if mode == "ack-close"
                    && let Some(channel) = weak.upgrade()
                {
                    channel.close(ErrorCode::ClosedChannel);
                }
            }
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);
            let weak = Rc::downgrade(&channel);
            let transport = transport.downgrade();

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
                if let Some(channel) = weak.upgrade()
                    && channel.close_reason().is_none()
                {
                    if mode == "end-close" {
                        channel.close(ErrorCode::ClosedChannel);
                    }

                    if mode == "end-disconnect" {
                        transport.handle_disconnect();
                    }

                    if mode == "end-open" {
                        transport.upgrade().unwrap().driver().open_calculator(9);
                    }
                }
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_calculator(7);
        LifecycleDriver::drain_tasks(&clock);

        if under_pressure {
            driver.set_pressure(MAX_BUFFERED_BYTES);
        }

        if channel.connection().is_some() {
            driver.receive_calculator(
                1,
                Frame::Close {
                    reason: ErrorCode::Denial.into(),
                },
            );
            LifecycleDriver::drain_tasks(&clock);
        }

        if under_pressure {
            driver.set_pressure(0);
            transport.downgrade().resume_writes();
            clock.advance(Duration::from_millis(20));
            LifecycleDriver::drain_tasks(&clock);
        }

        if mode == "end-open" {
            driver.receive_calculator(1, Frame::Ping);
            LifecycleDriver::drain_tasks(&clock);
        }

        match mode {
            "end-close" => {
                assert_eq!(channel.close_reason(), Some(ErrorCode::ClosedChannel));
                assert_eq!(
                    *events.borrow(),
                    [
                        "onOpen",
                        "Listen",
                        "onAck",
                        "Ack:7:1",
                        "onClose:Denial",
                        "onClose:ClosedChannel"
                    ],
                    "under_pressure={under_pressure}"
                );
            }
            "end-disconnect" => {
                assert_eq!(channel.close_reason(), Some(ErrorCode::ConnectionLoss));
                assert_eq!(
                    *events.borrow(),
                    [
                        "onOpen",
                        "Listen",
                        "onAck",
                        "Ack:7:1",
                        "onClose:Denial",
                        "onClose:ConnectionLoss"
                    ]
                );
            }
            "end-open" => {
                assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
                assert_eq!(channel.close_reason(), None);
                assert_eq!(
                    *events.borrow(),
                    [
                        "onOpen",
                        "Listen",
                        "onAck",
                        "Ack:7:1",
                        "onClose:Denial",
                        "onAck",
                        "Ack:9:1",
                        "Pong"
                    ]
                );
            }
            "ack-close" => {
                assert_eq!(channel.close_reason(), Some(ErrorCode::ClosedChannel));
                assert_eq!(
                    *events.borrow(),
                    [
                        "onOpen",
                        "Listen",
                        "onAck",
                        "Ack:7:1",
                        "Close:1",
                        "onClose:ClosedChannel"
                    ]
                );
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn should_stop_draining_after_session_end() {
    for (queued_count, reuse_wire_id, close_on_ack) in [
        (2usize, true, false),
        (2usize, false, false),
        (1usize, true, false),
        (1usize, true, true),
    ] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel = Rc::new(
            duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
                .listen()
                .unwrap(),
        );
        let callback_send_results = Rc::new(RefCell::new(Vec::new()));

        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);
            let weak = Rc::downgrade(&channel);
            let results = Rc::clone(&callback_send_results);

            move |_| {
                events.borrow_mut().push("onClose".to_owned());
                if let Some(channel) = weak.upgrade() {
                    results.borrow_mut().push(
                        channel
                            .send(&Notice {
                                text: "NEXT".into(),
                            })
                            .is_ok(),
                    );
                }
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        if !reuse_wire_id {
            let open_index = Cell::new(0u8);

            driver.set_random_hook(move |_| {
                let mut bytes = [0u8; 16];

                bytes[0] = open_index.get();
                open_index.set(open_index.get() + 1);

                bytes
            });
        }

        let item_len = if queued_count == 1 && !close_on_ack {
            66_000
        } else {
            34_000
        };

        for _ in 0..queued_count {
            channel
                .send(&Notice {
                    text: "a".repeat(item_len).into(),
                })
                .unwrap();
        }

        // Pre-fill a sibling channel if we want Ack submission itself to trigger synchronous flush.
        let sibling = close_on_ack.then(|| {
            let sibling = duplex_provider::Provider::<Calculator, _>::new(
                &transport,
                ChannelOptions::default(),
            )
            .listen()
            .unwrap();

            LifecycleDriver::drain_tasks(&clock);
            driver.open_calculator(1);
            LifecycleDriver::drain_tasks(&clock);
            sibling
                .send(&BinaryCheck::create_progress(Some(Some(
                    &"x".repeat(65_460),
                ))))
                .unwrap();

            sibling
        });
        let _ = &sibling;

        let close_once = Cell::new(true);

        driver.set_submit_hook(move |driver, slices| {
            let trigger = if close_on_ack {
                slices
                    .iter()
                    .flat_map(|slice| &slice.frames)
                    .any(|frame| matches!(frame, Frame::Ack { id: 7, .. }))
            } else {
                true
            };

            if trigger && close_once.replace(false) {
                driver.receive_tracking(
                    1,
                    Frame::Close {
                        reason: ErrorCode::ClosedChannel.into(),
                    },
                );
            }

            Submission::Complete
        });

        frames.borrow_mut().clear();
        events.borrow_mut().clear();

        driver.open_tracking(7);
        LifecycleDriver::drain_tasks(&clock);

        assert_eq!(channel.connection(), None);
        assert_eq!(*callback_send_results.borrow(), [true]);
        // No stale onAck for the closed session 7, and NEXT must not be sent before Open 8!
        assert!(
            !events.borrow().iter().any(|event| event == "onAck"),
            "stale onAck for ({queued_count}, {reuse_wire_id}, {close_on_ack}): {:?}",
            events.borrow()
        );

        let next_before_open8 = frames.borrow().iter().any(
            |(_, frame)| matches!(frame, Frame::Message { body, .. } if body.ends_with(b"NEXT")),
        );

        assert!(
            !next_before_open8,
            "NEXT leaked before Open 8 for ({queued_count}, {reuse_wire_id}, {close_on_ack}): {:?}",
            frames.borrow()
        );

        frames.borrow_mut().clear();
        events.borrow_mut().clear();

        driver.open_tracking(8);
        LifecycleDriver::drain_tasks(&clock);

        let connection = channel
            .connection()
            .expect("second session should activate");

        if reuse_wire_id {
            assert_eq!(connection, ConnectionId::FIRST);
        } else {
            assert_ne!(connection, ConnectionId::FIRST);
        }

        let next_messages: Vec<u32> = frames
            .borrow()
            .iter()
            .filter_map(|(connection, frame)| match frame {
                Frame::Message { body, .. } if body.ends_with(b"NEXT") => Some(*connection),
                _ => None,
            })
            .collect();

        assert_eq!(
            next_messages,
            [connection.value()],
            "NEXT should be sent exactly once after Open 8 for ({queued_count}, {reuse_wire_id}, {close_on_ack})"
        );
        assert!(events.borrow().iter().any(|event| event == "onAck"));
    }
}

#[test]
fn should_fail_uncommitted_direct_send_for_retired_session() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let channel =
        duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);

    channel
        .send(&Notice {
            text: "q".repeat(66_000).into(),
        })
        .unwrap();

    // Use a sibling just below 64 KiB so Ack for Open 7 triggers a synchronous flush, then stall before flush_queue runs.
    let sibling =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    LifecycleDriver::drain_tasks(&clock);
    sibling
        .send(&BinaryCheck::create_progress(Some(Some(
            &"x".repeat(65_460),
        ))))
        .unwrap();

    let stall_after_ack = Rc::new(Cell::new(true));

    driver.set_submit_hook({
        let stall_after_ack = Rc::clone(&stall_after_ack);

        move |driver, slices| {
            if stall_after_ack.get()
                && slices
                    .iter()
                    .flat_map(|slice| &slice.frames)
                    .any(|frame| matches!(frame, Frame::Ack { id: 7, .. }))
            {
                stall_after_ack.set(false);
                driver.set_pressure(MAX_BUFFERED_BYTES);
            }

            Submission::Complete
        }
    });

    driver.open_tracking(7);
    assert!(
        !stall_after_ack.get(),
        "Ack should flush synchronously and stall queued drain"
    );
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

    // Release pressure without running resume_writes, and close session 1 when the direct send flushes the queued item.
    driver.set_pressure(0);

    let close_during_flush = Cell::new(true);

    driver.set_submit_hook(move |driver, _| {
        if close_during_flush.replace(false) {
            driver.receive_tracking(
                1,
                Frame::Close {
                    reason: ErrorCode::Denial.into(),
                },
            );
        }

        Submission::Complete
    });
    frames.borrow_mut().clear();

    let result = channel.send(&Notice {
        text: "DIRECT".into(),
    });

    LifecycleDriver::drain_tasks(&clock);

    assert_eq!(result, Err(Error::ChannelEnd(ErrorCode::Denial)));
    assert!(
        !frames.borrow().iter().any(|(_, frame)| {
            matches!(frame, Frame::Message { body, .. } if body.ends_with(b"DIRECT"))
        }),
        "retired direct send must not be emitted: {:?}",
        frames.borrow()
    );
}

#[test]
fn should_ignore_stale_close_work_when_connection_id_is_reused() {
    let options = ChannelOptions {
        health_check: Some(HealthCheckSetting::On(HealthCheck {
            interval: Duration::from_millis(50),
            unhealthy_threshold: 1,
            close_threshold: 1,
        })),
        ..ChannelOptions::default()
    };
    // Use a sibling channel's unresolved fragment mark so Work::Close(token_1) stays queued in DispatchOrder
    // while session 1 times out and session 2 reuses ConnectionId(1).
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let channel = duplex_provider::Provider::<Calculator, _>::new(&transport, options)
        .listen()
        .unwrap();
    let _sibling = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let (logs, record_log) = Recorder::create();
    let (closes, record_close) = Recorder::create();

    channel.subscribe::<Log>(move |log, _next| record_log(log.text.to_owned()));
    channel.subscribe_close(move |end| record_close(end.reason()));

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(7);
    driver.open_tracking(1);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

    // Place an unresolved fragmented notification mark on the sibling channel.
    let sibling_notice = Frame::Message {
        type_id: TrackingEvent::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&TrackingEvent {
            text: "hold".into(),
        }),
    }
    .to_bytes();

    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: false,
            bytes: sibling_notice[..3].to_vec(),
        },
    );

    // Queue Close(Denial) on session 1 (ConnectionId(1)): held behind the sibling's fragment mark.
    driver.receive_calculator(
        1,
        Frame::Close {
            reason: ErrorCode::Denial.into(),
        },
    );

    // Retire session 1 via health check timeout while Work::Close(token_1) is still queued in DispatchOrder.
    channel.check();
    channel.check();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), None);
    assert_eq!(*closes.borrow(), [ErrorCode::Timeout]);

    // Open session 2 with the SAME ConnectionId(1)!
    driver.open_calculator(8);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

    // Queue notification "s2" + Close(ClosedChannel) on session 2 (held behind Work::Close(token_1)!).
    driver.receive_slice(
        Calculation::CHANNEL_ID,
        Role::Client,
        1,
        vec![
            Frame::Message {
                type_id: Log::ID,
                id: None,
                body: BinaryCodec::encode_bytes(&CalculatorFixture::create_log("s2")),
            },
            Frame::Close {
                reason: ErrorCode::ClosedChannel.into(),
            },
        ],
    );

    // Release the sibling's fragment mark so DispatchQueue runs:
    // 1. Stale Work::Close(token_1) — MUST NOT consume session 2's PendingClose!
    // 2. Notification("s2") — MUST be delivered!
    // 3. Work::Close(token_2) — MUST close session 2 with ClosedChannel!
    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: true,
            bytes: sibling_notice[3..].to_vec(),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    assert_eq!(*logs.borrow(), ["s2"]);
    assert_eq!(
        *closes.borrow(),
        [ErrorCode::Timeout, ErrorCode::ClosedChannel]
    );
}

#[test]
fn should_preserve_committed_prefix_when_custom_encoding_unwinds() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    for nested in [false, true] {
        let (user, calculator, queue) = ReentrantCodec::create_pair();
        let (logs, record) = Recorder::create();

        calculator.subscribe::<Log>(move |log, _| record(log.text.to_owned()));
        queue.deliver();
        user.send(&CalculatorFixture::create_log("prefix")).unwrap();

        let inner = user.clone();

        ReentrantCodec::with_encode_hook(move || {
            if nested {
                inner
                    .send(&CalculatorFixture::create_log("nested"))
                    .unwrap();
            }

            panic!("custom codec failed");
        });

        let result = catch_unwind(AssertUnwindSafe(|| {
            user.send(&CalculatorFixture::create_log("outer"))
        }));

        assert!(result.is_err());

        user.send(&CalculatorFixture::create_log("after")).unwrap();
        queue.deliver();

        if nested {
            assert_eq!(*logs.borrow(), ["prefix", "nested", "after"]);
        } else {
            assert_eq!(*logs.borrow(), ["prefix", "after"]);
        }
    }
}

#[test]
fn should_allow_reentrant_send_from_user_codec() {
    let (user, calculator, queue) = ReentrantCodec::create_pair();
    let logs = Rc::new(RefCell::new(Vec::new()));

    calculator.subscribe::<Log>({
        let logs = Rc::clone(&logs);

        move |log, _next| logs.borrow_mut().push(log.text.to_owned())
    });
    queue.deliver();
    assert!(user.connection().is_some());

    let inner_user = user.clone();
    let inner_result = Rc::new(RefCell::new(None));

    ReentrantCodec::with_encode_hook({
        let inner_result = Rc::clone(&inner_result);

        move || {
            let result = inner_user.send(&CalculatorFixture::create_log("inner"));

            inner_result.replace(Some(result));
        }
    });

    let outer_result = user.send(&CalculatorFixture::create_log("outer"));

    ReentrantCodec::clear_encode_hook();
    queue.deliver();

    assert_eq!(outer_result, Ok(()));
    assert_eq!(*inner_result.borrow(), Some(Ok(())));
    assert_eq!(*logs.borrow(), ["inner", "outer"]);
}

#[test]
fn should_reject_outer_send_when_user_codec_closes_or_disconnects() {
    for disconnect in [false, true] {
        let (user, calculator, queue) = ReentrantCodec::create_pair();
        let logs = Rc::new(RefCell::new(Vec::new()));

        calculator.subscribe::<Log>({
            let logs = Rc::clone(&logs);

            move |log, _next| logs.borrow_mut().push(log.text.to_owned())
        });
        queue.deliver();
        assert!(user.connection().is_some());

        let inner_user = user.clone();
        let transport = queue.transport(Role::Client).downgrade();

        ReentrantCodec::with_encode_hook(move || {
            if disconnect {
                transport.handle_disconnect();
            } else {
                inner_user.close(ErrorCode::Denial);
            }
        });

        let outer_result = user.send(&CalculatorFixture::create_log("after-close"));

        ReentrantCodec::clear_encode_hook();
        queue.deliver();

        let expected = if disconnect {
            ErrorCode::ConnectionLoss
        } else {
            ErrorCode::Denial
        };

        assert_eq!(
            outer_result,
            Err(Error::ChannelEnd(expected)),
            "disconnect={disconnect}"
        );
        assert!(
            logs.borrow().is_empty(),
            "outer send must not be delivered after close (disconnect={disconnect}): {:?}",
            logs.borrow()
        );
    }
}

#[test]
fn should_allow_reentrant_wake() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    calculator.handle(|add: Add, responder, _next| {
        responder.respond(add.a + add.b);
    });

    let mut pending = Box::pin(user.send(&calculator_client::Add { a: 7, b: 8 }).unwrap());
    let reentered = Arc::new(AtomicBool::new(false));
    let waker = CallbackWaker::create({
        let reentered = Arc::clone(&reentered);

        move || {
            reentered.store(true, Ordering::SeqCst);
        }
    });

    assert!(
        pending
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    // Replace with a waker that re-enters the channel synchronously during ExchangeStore wake!
    let (user2, calculator2, queue2) = Memory::create_connected_pair::<User, Calculator>();

    calculator2.handle(|add: Add, responder, _next| {
        responder.respond(add.a + add.b);
    });

    let mut pending2 = Box::pin(user2.send(&calculator_client::Add { a: 3, b: 4 }).unwrap());
    let reentrant_send_ok = Rc::new(Cell::new(false));
    let probe_user = user2.clone();
    let probe_flag = Rc::clone(&reentrant_send_ok);

    // Use thread-local slot so the Send+Sync Wake can call the local Channel synchronously.
    thread_local! {
        static WAKE_ACTION: RefCell<Option<Box<dyn FnMut()>>> = RefCell::default();
    }

    WAKE_ACTION.with(|slot| {
        slot.replace(Some(Box::new(move || {
            let ok = probe_user
                .send(&CalculatorFixture::create_log("from-wake"))
                .is_ok();

            probe_flag.set(ok);
        })));
    });

    let reentrant_waker = CallbackWaker::create(|| {
        WAKE_ACTION.with(|slot| {
            if let Some(mut action) = slot.borrow_mut().take() {
                action();
            }
        });
    });

    assert!(
        pending2
            .as_mut()
            .poll(&mut Context::from_waker(&reentrant_waker))
            .is_pending()
    );

    queue.deliver();
    queue2.deliver();

    assert!(reentered.load(Ordering::SeqCst));
    assert!(reentrant_send_ok.get());
    assert_eq!(Executor::poll_ready_output(pending), Ok(15));
    assert_eq!(Executor::poll_ready_output(pending2), Ok(7));
}

#[test]
fn should_release_only_completed_marks() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let first = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let second = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let (order, record) = Recorder::create();

    first.subscribe::<Log>({
        let record = record.clone();

        move |log, _next| record(format!("first:{}", log.text))
    });
    second.subscribe::<TrackingEvent>({
        let record = record.clone();

        move |event, _next| record(format!("second:{}", event.text))
    });

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(1);
    driver.open_tracking(2);
    LifecycleDriver::drain_tasks(&clock);

    let first_bytes = Frame::Message {
        type_id: Log::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&CalculatorFixture::create_log("one")),
    }
    .to_bytes();
    let second_bytes = Frame::Message {
        type_id: TrackingEvent::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&TrackingEvent { text: "two".into() }),
    }
    .to_bytes();

    // Start fragmented notification on channel 1 (mark 1), then on channel 2 (mark 2).
    driver.receive_calculator(
        1,
        Frame::Fragment {
            is_last: false,
            bytes: first_bytes[..3].to_vec(),
        },
    );
    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: false,
            bytes: second_bytes[..3].to_vec(),
        },
    );

    // Complete channel 2 first: must stay ordered behind channel 1's unresolved mark!
    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: true,
            bytes: second_bytes[3..].to_vec(),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert!(
        order.borrow().is_empty(),
        "second notification must wait for earlier mark: {:?}",
        order.borrow()
    );

    // Now start a third mark on channel 2 before retiring channel 1.
    let third_bytes = Frame::Message {
        type_id: TrackingEvent::ID,
        id: None,
        body: BinaryCodec::encode_bytes(&TrackingEvent {
            text: "three".into(),
        }),
    }
    .to_bytes();

    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: false,
            bytes: third_bytes[..3].to_vec(),
        },
    );

    // Retire channel 1's session: releases ONLY mark 1, delivering "two" while mark 3 remains intact!
    first.close(ErrorCode::ClosedChannel);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(*order.borrow(), ["second:two"]);

    // Enqueue another notification on channel 2: must wait behind mark 3.
    driver.receive_tracking(
        1,
        Frame::Message {
            type_id: TrackingEvent::ID,
            id: None,
            body: BinaryCodec::encode_bytes(&TrackingEvent {
                text: "four".into(),
            }),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(*order.borrow(), ["second:two"]);

    // Completing mark 3 delivers "three" then "four" in exact order.
    driver.receive_tracking(
        1,
        Frame::Fragment {
            is_last: true,
            bytes: third_bytes[3..].to_vec(),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        *order.borrow(),
        ["second:two", "second:three", "second:four"]
    );
}

#[test]
fn should_isolate_write_grants() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let responders = Rc::new(RefCell::new(Vec::new()));

    calculator.handle({
        let responders = Rc::clone(&responders);

        move |_: Add, responder, _next| responders.borrow_mut().push(responder)
    });

    let first_reply = user.send(&calculator_client::Add { a: 1, b: 2 }).unwrap();
    let second_reply = user.send(&calculator_client::Add { a: 3, b: 4 }).unwrap();

    queue.deliver();

    let mut list = responders.borrow_mut();
    let second_responder = list.pop().unwrap();
    let first_responder = list.pop().unwrap();

    drop(list);

    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let mut first_write = Box::pin(first_responder.respond_with(|| 3));
    let mut second_write = Box::pin(second_responder.respond_with(|| 7));

    assert!(Executor::poll(&mut first_write).is_pending());
    assert!(Executor::poll(&mut second_write).is_pending());

    // Capacity returns: grant goes to first_write.
    queue.resume(Role::Provider);
    queue.notify_capacity(Role::Provider);

    // Sibling second_write MUST NOT steal first_write's grant!
    assert!(Executor::poll(&mut second_write).is_pending());

    // Dropping/cancelling first_write releases the grant and allows second_write to proceed!
    drop(first_write);
    queue.run_tasks();
    assert_eq!(Executor::poll(&mut second_write), Poll::Ready(Ok(())));

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(first_reply),
        Err(Error::Rejection(ErrorCode::DroppedMessage))
    );
    assert_eq!(Executor::poll_ready_output(second_reply), Ok(7));
}

#[test]
fn should_grant_the_next_writer_after_a_write_waker_panics() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let responders = Rc::new(RefCell::new(Vec::new()));

    calculator.handle({
        let responders = Rc::clone(&responders);

        move |_: Add, responder, _next| responders.borrow_mut().push(responder)
    });

    let replies = [1, 2].map(|a| user.send(&calculator_client::Add { a, b: 0 }).unwrap());

    queue.deliver();
    queue.stall(Role::Provider, MAX_BUFFERED_BYTES);

    let mut writes = responders
        .take()
        .into_iter()
        .map(|responder| Box::pin(responder.respond_with(|| 7)))
        .collect::<Vec<_>>();
    let was_woken = Arc::new(AtomicBool::new(false));
    let wakers = [
        CallbackWaker::create(|| panic!("write waker")),
        CallbackWaker::create({
            let was_woken = Arc::clone(&was_woken);

            move || was_woken.store(true, Ordering::Relaxed)
        }),
    ];

    for (write, waker) in writes.iter_mut().zip(&wakers) {
        assert!(
            write
                .as_mut()
                .poll(&mut Context::from_waker(waker))
                .is_pending()
        );
    }

    queue.resume(Role::Provider);

    let payload = TeardownFixture::catch(|| queue.notify_capacity(Role::Provider));

    TeardownFixture::assert_message(&*payload, "write waker");
    queue.run_tasks();
    assert!(was_woken.load(Ordering::Relaxed));
    for write in writes.iter_mut().rev() {
        assert_eq!(Executor::poll(write), Poll::Ready(Ok(())));
    }

    queue.deliver();
    for reply in replies {
        assert_eq!(Executor::poll_ready_output(reply), Ok(7));
    }
}

#[test]
fn should_ignore_responses_before_request_dispatch() {
    for limit in [512, 131_072] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions {
                max_message: Some(limit),
                ..ChannelOptions::without_health_checks()
            },
        )
        .listen()
        .unwrap();
        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);

        let first = channel
            .send(&Confirm {
                question: "a".repeat(30).into(),
            })
            .unwrap();
        let second = channel
            .send(&Confirm {
                question: "b".repeat(30).into(),
            })
            .unwrap();

        // The first request exhausts the remaining capacity before the second can be encoded.
        driver.set_pressure(MAX_BUFFERED_BYTES - 30);
        driver.set_submit_hook(|driver, slices| {
            if slices.iter().any(|slice| {
                slice
                    .frames
                    .iter()
                    .any(|frame| matches!(frame, Frame::Message { id: Some(0), .. }))
            }) {
                driver.set_pressure(MAX_BUFFERED_BYTES);
            }

            Submission::Complete
        });

        driver.open_calculator(1);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
        assert!(
            frames
                .borrow()
                .iter()
                .any(|(_, frame)| matches!(frame, Frame::Message { id: Some(0), .. })),
            "first Confirm should have flushed: {:?}",
            frames.borrow()
        );
        assert!(
            !frames
                .borrow()
                .iter()
                .any(|(_, frame)| matches!(frame, Frame::Message { id: Some(1), .. })),
            "second Confirm must still be queued before unsolicited ResponseItem: {:?}",
            frames.borrow()
        );

        for frame in [
            Frame::ResponseItem {
                id: 1,
                body: vec![0; 65_537],
            },
            Frame::ResponseStart {
                id: 1,
                body: vec![0; 65_537],
            },
            Frame::ResponseEnd {
                id: 1,
                body: vec![0; 65_537],
            },
            Frame::ResponseEnd {
                id: 1,
                body: BinaryCodec::encode_bytes(&false),
            },
            Frame::Failure {
                id: 1,
                code: 1,
                body: vec![],
            },
        ] {
            driver.receive_calculator(1, frame);
            LifecycleDriver::drain_tasks(&clock);
        }

        driver.set_pressure(0);
        transport.downgrade().resume_writes();
        LifecycleDriver::drain_tasks(&clock);

        assert!(
            frames
                .borrow()
                .iter()
                .any(|(_, frame)| matches!(frame, Frame::Message { id: Some(1), .. })),
            "second queued Confirm must still be flushed: {:?}",
            frames.borrow()
        );
        assert!(
            !frames
                .borrow()
                .iter()
                .any(|(_, frame)| matches!(frame, Frame::Cancel { .. })),
            "unsolicited ResponseItem must not emit Cancel: {:?}",
            frames.borrow()
        );

        driver.receive_calculator(
            1,
            Frame::ResponseEnd {
                id: 0,
                body: BinaryCodec::encode_bytes(&true),
            },
        );
        driver.receive_calculator(
            1,
            Frame::ResponseEnd {
                id: 1,
                body: BinaryCodec::encode_bytes(&true),
            },
        );
        LifecycleDriver::drain_tasks(&clock);

        assert_eq!(Executor::poll_ready_output(first), Ok(true));
        assert_eq!(Executor::poll_ready_output(second), Ok(true));
    }
}

#[test]
fn should_skip_rejection_when_inbound_input_closes_before_invalid_item() {
    use duplex_test_support::fixtures::calculator_v2_provider as v2;
    use duplex_test_support::fixtures::migration::CalculationMigration1;

    use crate::support::lifecycle::DropInputOnItemMigration;

    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let mut channel = duplex_provider::Provider::<v2::Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    );
    let stored_input = Rc::new(RefCell::new(None));
    let stored_responder = Rc::new(RefCell::new(None));
    let migrated = Rc::new(Cell::new(false));

    DropInputOnItemMigration::new(Rc::clone(&stored_input), Rc::clone(&migrated))
        .attach(&mut channel);

    let channel = channel.listen().unwrap();

    channel.handle({
        let stored_input = Rc::clone(&stored_input);
        let stored_responder = Rc::clone(&stored_responder);

        move |_: v2::Sum, (incoming_stream, responder), _next| {
            // Keep IncomingStream alive so find_input_target succeeds and read_segment runs.
            stored_input.replace(Some(incoming_stream));
            stored_responder.replace(Some(responder));
        }
    });

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    // Open with v1 protocol so incoming Sum items run through CalculationMigration1.
    driver.open_calculator(1);
    LifecycleDriver::drain_tasks(&clock);

    // Send Sum request (exchange_id 1).
    driver.receive_calculator(
        1,
        Frame::Message {
            type_id: Sum::ID,
            id: Some(1),
            body: BinaryCodec::encode_bytes(&Sum {}),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert!(stored_input.borrow().is_some());
    assert!(stored_responder.borrow().is_some());
    frames.borrow_mut().clear();

    // Send a MessageItem whose migration drops IncomingStream during read_segment and returns
    // an error: push_inbound_stream_event returns false so receive_message_stream must skip
    // rejection instead of failing the exchange.
    driver.receive_calculator(
        1,
        Frame::MessageItem {
            id: 1,
            body: BinaryCodec::encode_bytes(&10i64),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    assert!(migrated.get(), "migration callback must have executed");
    assert!(
        stored_input.borrow().is_none(),
        "migration callback must have dropped IncomingStream"
    );
    assert!(
        !frames
            .borrow()
            .iter()
            .any(|(_, frame)| matches!(frame, Frame::Failure { .. })),
        "dropped inbound stream during migration must not trigger rejection: {:?}",
        frames.borrow()
    );

    let responder = stored_responder.borrow_mut().take().unwrap();

    responder.respond(42);
    LifecycleDriver::drain_tasks(&clock);

    assert!(
        frames.borrow().iter().any(|(_, frame)| {
            matches!(frame, Frame::ResponseEnd { id: 1, body } if *body == BinaryCodec::encode_bytes(&42i64))
        }),
        "responder should still complete cleanly: {:?}",
        frames.borrow()
    );
}

#[test]
fn should_abort_cancellation_when_write_grant_wake_settles_entry() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);

    driver.acknowledge_calculator(Calculation::VERSION.minor);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(user.connection(), Some(ConnectionId::FIRST));

    // Send Sum request (exchange_id 0) and flush it so entry is InFlight (Response).
    let (mut writer, reply) = user.send(&calculator_client::Sum {}).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();

    // Stall writes so writer.send(&10) registers a write capacity waiter.
    driver.set_pressure(MAX_BUFFERED_BYTES);

    let mut send_future = Box::pin(writer.send(&10));
    let woke = Rc::new(Cell::new(false));

    thread_local! {
        static CANCEL_WAKE: RefCell<Option<Box<dyn FnMut()>>> = RefCell::default();
    }

    CANCEL_WAKE.with(|slot| {
        let transport_for_wake = transport.clone();
        let woke = Rc::clone(&woke);

        slot.replace(Some(Box::new(move || {
            woke.set(true);
            // During invalidate_write's wake inside cancel_outbound, settle the exchange
            // synchronously via peer ResponseEnd.
            transport_for_wake.driver().receive_slice(
                Calculation::CHANNEL_ID,
                Role::Provider,
                1,
                vec![Frame::ResponseEnd {
                    id: 0,
                    body: BinaryCodec::encode_bytes(&99i64),
                }],
            );
        })));
    });

    let reentrant_waker = CallbackWaker::create(|| {
        CANCEL_WAKE.with(|slot| {
            if let Some(mut action) = slot.borrow_mut().take() {
                action();
            }
        });
    });

    assert!(
        send_future
            .as_mut()
            .poll(&mut Context::from_waker(&reentrant_waker))
            .is_pending()
    );

    // Dropping reply triggers cancel_outbound -> invalidate_write -> wakes reentrant_waker ->
    // settles entry to Outcome -> cancel_outbound rechecks state and aborts cancellation!
    drop(reply);
    assert!(woke.get());

    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);

    assert!(
        !frames
            .borrow()
            .iter()
            .any(|(_, frame)| matches!(frame, Frame::Cancel { .. })),
        "cancellation must abort when wake settles the entry: {:?}",
        frames.borrow()
    );
    drop(send_future);
    drop(writer);
}

#[test]
fn should_ignore_a_repeat_during_the_refusal_capacity_check() {
    use duplex_test_support::frames::Version;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.on_capacity({
        let transport = transport.clone();

        move || transport.driver().open_calculator(7)
    });
    driver.receive_calculator(
        0,
        Frame::Open {
            id: 7,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint: Calculation::VERSIONS[1].fingerprint ^ 1,
            payload: vec![],
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), None);
    assert!(matches!(
        frames.take().as_slice(),
        [(_, Frame::Refuse { id: 7, reason, .. })] if *reason == u32::from(ErrorCode::VersionMismatch)
    ));

    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
}

#[test]
fn should_preserve_an_unsent_refusal_on_open_retry() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    frames.borrow_mut().clear();
    driver.set_pressure(MAX_BUFFERED_BYTES);
    driver.receive_calculator(
        0,
        Frame::Open {
            id: 7,
            core: duplex_test_support::frames::Version { major: 1, minor: 0 },
            protocol: duplex_test_support::frames::Version { major: 1, minor: 1 },
            fingerprint: Calculation::VERSIONS[1].fingerprint ^ 1,
            payload: vec![],
        },
    );
    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert!(frames.borrow().is_empty());
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), None);
    assert!(matches!(
        frames.take().as_slice(),
        [(_, Frame::Refuse { id: 7, reason, .. })] if *reason == u32::from(ErrorCode::VersionMismatch)
    ));

    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Ack { id: 7, .. })]
    ));
}

#[test]
fn should_advertise_the_listener_after_an_incompatible_open_during_retirement() {
    use duplex_test_support::frames::Version;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
    frames.borrow_mut().clear();

    let (starts, record) = Recorder::create();

    channel.subscribe_open(move |_| record(()));
    channel.subscribe_close({
        let transport = transport.clone();

        move |_| {
            transport.driver().receive_calculator(
                0,
                Frame::Open {
                    id: 8,
                    core: Version { major: 1, minor: 0 },
                    protocol: Version { major: 1, minor: 1 },
                    fingerprint: Calculation::VERSIONS[1].fingerprint ^ 1,
                    payload: Vec::new(),
                },
            );
        }
    });

    driver.set_pressure(MAX_BUFFERED_BYTES);
    driver.receive_calculator(
        1,
        Frame::Close {
            reason: ErrorCode::ClosedChannel.into(),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert!(frames.borrow().is_empty());
    assert_eq!(channel.connection(), None);
    assert_eq!(starts.borrow().len(), 1);
    driver.set_pressure(0);
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);
    assert!(matches!(frames.take().as_slice(), [(0, Frame::Listen)]));
    driver.open_calculator(9);
    LifecycleDriver::drain_tasks(&clock);
    assert!(matches!(
        frames.take().as_slice(),
        [(0, Frame::Ack { id: 9, .. })]
    ));
}

#[test]
fn should_accept_a_response_during_request_submission() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let channel = duplex_provider::Provider::<Calculator, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let driver = transport.driver();

    driver.open_calculator(1);
    LifecycleDriver::drain_tasks(&clock);
    driver.set_submit_hook(|driver, slices| {
        for frame in slices.iter().flat_map(|slice| &slice.frames) {
            if let Frame::Message { id: Some(id), .. } = frame {
                driver.receive_calculator(
                    1,
                    Frame::ResponseEnd {
                        id: *id,
                        body: BinaryCodec::encode_bytes(&true),
                    },
                );
            }
        }

        Submission::Complete
    });

    let request = Confirm {
        question: "a".repeat(32_764).into(),
    };
    let first = channel.send(&request).unwrap();
    let second = channel.send(&request).unwrap();

    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(Executor::poll_ready_output(first), Ok(true));
    assert_eq!(Executor::poll_ready_output(second), Ok(true));
}

#[test]
fn should_defer_next_open_during_timeout_close_flush() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let options = ChannelOptions {
        health_check: Some(HealthCheckSetting::On(HealthCheck {
            interval: Duration::from_millis(50),
            unhealthy_threshold: 1,
            close_threshold: 1,
        })),
        ..ChannelOptions::default()
    };
    let channel = Rc::new(
        duplex_provider::Provider::<Calculator, _>::new(&transport, options)
            .listen()
            .unwrap(),
    );
    let sibling = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();
    let submit_reply = Rc::new(RefCell::new(None));
    let close_reply = Rc::new(RefCell::new(None));
    let conn_in_close_hook = Rc::new(RefCell::new(Vec::new()));
    let conn_in_submit_hook = Rc::new(Cell::new(None));

    channel.subscribe_ack({
        let events = Rc::clone(&events);

        move |_| events.borrow_mut().push("onAck".to_owned())
    });
    channel.subscribe_close({
        let events = Rc::clone(&events);
        let channel = Rc::clone(&channel);
        let close_reply = Rc::clone(&close_reply);
        let conn_in_close_hook = Rc::clone(&conn_in_close_hook);

        move |end| {
            events
                .borrow_mut()
                .push(format!("onClose:{:?}", end.reason()));
            conn_in_close_hook
                .borrow_mut()
                .push(channel.connection().is_some());
            if close_reply.borrow().is_none() {
                let pending = channel
                    .send(&Confirm {
                        question: "s2-from-close".into(),
                    })
                    .expect("reentrant send from onClose queues for next session");

                close_reply.replace(Some(pending));
            }
        }
    });

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(7);
    driver.open_tracking(1);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

    // Advance one missed check, then fill a batch near 65_536 so writing Close(Timeout) flushes
    // synchronously inside post_close.
    channel.check();
    driver.set_writable(false);
    sibling
        .send(&Notice {
            text: "x".repeat(65_560).into(),
        })
        .unwrap();
    driver.set_writable(true);
    events.borrow_mut().clear();
    frames.borrow_mut().clear();

    let fired = Cell::new(false);

    driver.set_submit_hook({
        let channel = Rc::clone(&channel);
        let submit_reply = Rc::clone(&submit_reply);
        let conn_in_submit_hook = Rc::clone(&conn_in_submit_hook);

        move |driver, slices| {
            let has_close = slices
                .iter()
                .flat_map(|slice| &slice.frames)
                .any(|frame| matches!(frame, Frame::Close { .. }));

            if has_close && !fired.replace(true) {
                driver.open_calculator(8);
                // Second competing Open during the same retirement must be ignored (first wins).
                driver.open_calculator(9);
                conn_in_submit_hook.set(Some(channel.connection().is_some()));

                let pending = channel
                    .send(&Confirm {
                        question: "s2-from-submit".into(),
                    })
                    .expect("send during Close flush queues for next session");

                submit_reply.replace(Some(pending));
            }

            Submission::Complete
        }
    });

    channel.check();
    LifecycleDriver::drain_tasks(&clock);

    assert_eq!(conn_in_submit_hook.get(), Some(false));
    assert_eq!(*conn_in_close_hook.borrow(), [false]);
    assert_eq!(channel.connection(), Some(ConnectionId::FIRST));
    assert_eq!(channel.close_reason(), None);

    let event_log = events.borrow().clone();
    let close_pos = event_log
        .iter()
        .position(|event| event == "onClose:Timeout")
        .expect("onClose:Timeout must fire");
    let ack_pos = event_log
        .iter()
        .position(|event| event == "onAck")
        .expect("onAck must fire for replacement session");

    assert!(
        close_pos < ack_pos,
        "old onClose must precede replacement onAck: {event_log:?}"
    );
    assert!(
        frames.borrow().iter().any(|(_, frame)| matches!(
            frame,
            Frame::Ack {
                id: 8,
                connection: 1,
                ..
            }
        )),
        "first captured Open(8) must be acknowledged: {:?}",
        frames.borrow()
    );
    assert!(
        !frames
            .borrow()
            .iter()
            .any(|(_, frame)| matches!(frame, Frame::Ack { id: 9, .. })),
        "second competing Open(9) must not replace first captured Open(8): {:?}",
        frames.borrow()
    );

    // Reply to both fresh-session requests and verify both resolve with real valid responses.
    driver.receive_calculator(
        1,
        Frame::ResponseEnd {
            id: 0,
            body: BinaryCodec::encode_bytes(&true),
        },
    );
    driver.receive_calculator(
        1,
        Frame::ResponseEnd {
            id: 1,
            body: BinaryCodec::encode_bytes(&true),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    assert_eq!(
        Executor::poll_ready_output(submit_reply.borrow_mut().take().unwrap()),
        Ok(true)
    );
    assert_eq!(
        Executor::poll_ready_output(close_reply.borrow_mut().take().unwrap()),
        Ok(true)
    );
}

#[test]
fn should_suppress_captured_open_when_close_hook_closes_channel() {
    for disconnect in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let options = ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                interval: Duration::from_millis(50),
                unhealthy_threshold: 1,
                close_threshold: 1,
            })),
            ..ChannelOptions::default()
        };
        let channel = Rc::new(
            duplex_provider::Provider::<Calculator, _>::new(&transport, options)
                .listen()
                .unwrap(),
        );
        let sibling = duplex_provider::Provider::<Tracker, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);
            let channel = Rc::clone(&channel);
            let transport = transport.downgrade();

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
                if channel.close_reason().is_none() {
                    if disconnect {
                        transport.handle_disconnect();
                    } else {
                        channel.close(ErrorCode::Denial);
                    }
                }
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_calculator(7);
        driver.open_tracking(1);
        LifecycleDriver::drain_tasks(&clock);

        channel.check();
        driver.set_writable(false);
        sibling
            .send(&Notice {
                text: "x".repeat(65_560).into(),
            })
            .unwrap();
        driver.set_writable(true);
        events.borrow_mut().clear();
        frames.borrow_mut().clear();

        let fired = Cell::new(false);

        driver.set_submit_hook(move |driver, slices| {
            let has_close = slices
                .iter()
                .flat_map(|slice| &slice.frames)
                .any(|frame| matches!(frame, Frame::Close { .. }));

            if has_close && !fired.replace(true) {
                driver.open_calculator(8);
            }

            Submission::Complete
        });

        channel.check();
        LifecycleDriver::drain_tasks(&clock);

        let expected = if disconnect {
            ErrorCode::ConnectionLoss
        } else {
            ErrorCode::Denial
        };

        assert_eq!(channel.connection(), None, "disconnect={disconnect}");
        assert_eq!(
            channel.close_reason(),
            Some(expected),
            "disconnect={disconnect}"
        );
        assert!(
            !events.borrow().iter().any(|event| event == "onAck"),
            "captured Open must not activate after nested close/disconnect: {:?}",
            events.borrow()
        );
        assert!(
            !frames
                .borrow()
                .iter()
                .any(|(_, frame)| matches!(frame, Frame::Ack { id: 8, .. } | Frame::Listen)),
            "no Ack or Listen may be emitted after nested close/disconnect: {:?}",
            frames.borrow()
        );
    }
}

#[test]
fn should_protect_retirement_during_strategy_release_on_end() {
    use duplex_test_support::fixtures::tracking_provider::{Echo, Status};

    use crate::support::lifecycle::ReleaseHookStrategy;

    for close_on_release in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let frames = Rc::new(RefCell::new(Vec::new()));
        let (transport, clock) =
            LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
        let channel = Rc::new(
            duplex_provider::Provider::<Tracker, _>::new(
                &transport,
                ChannelOptions::without_health_checks(),
            )
            .listen()
            .unwrap(),
        );
        let released = Rc::new(Cell::new(false));
        let conn_in_release = Rc::new(Cell::new(None));
        let conn_in_close_hook = Rc::new(RefCell::new(Vec::new()));
        let close_future = channel.close_event();

        channel.handle(|echo: Echo, responder, _next| responder.respond(echo.value));

        transport
            .register_strategy(ReleaseHookStrategy::new({
                let transport = transport.clone();
                let channel = Rc::clone(&channel);
                let released = Rc::clone(&released);
                let conn_in_release = Rc::clone(&conn_in_release);

                move || {
                    released.set(true);
                    transport.driver().open_tracking(8);
                    conn_in_release.set(Some(channel.connection().is_some()));

                    if close_on_release {
                        channel.close(ErrorCode::Denial);
                    } else {
                        channel
                            .send(&Notice {
                                text: "from-release".into(),
                            })
                            .expect("send during strategy release queues for next session");
                    }
                }
            }))
            .unwrap();

        channel.subscribe_ack({
            let events = Rc::clone(&events);

            move |_| events.borrow_mut().push("onAck".to_owned())
        });
        channel.subscribe_close({
            let events = Rc::clone(&events);
            let channel = Rc::clone(&channel);
            let conn_in_close_hook = Rc::clone(&conn_in_close_hook);

            move |end| {
                events
                    .borrow_mut()
                    .push(format!("onClose:{:?}", end.reason()));
                conn_in_close_hook
                    .borrow_mut()
                    .push(channel.connection().is_some());
            }
        });

        let driver = transport.driver();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_tracking(7);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

        // Bind strategy to Session 1 so handle_end invokes transport.release(route) -> release().
        channel
            .sender()
            .unwrap()
            .bind_delivery::<Status<'static>, ReleaseHookStrategy>(())
            .unwrap();
        events.borrow_mut().clear();
        frames.borrow_mut().clear();

        // Peer closes Session 1 (notify_remote = false): triggers OnEnd + transport.release(route).
        driver.receive_tracking(
            1,
            Frame::Close {
                reason: ErrorCode::ClosedChannel.into(),
            },
        );
        LifecycleDriver::drain_tasks(&clock);

        assert!(released.get(), "strategy release hook must have executed");
        assert_eq!(conn_in_release.get(), Some(false));

        if close_on_release {
            assert_eq!(channel.connection(), None);
            assert_eq!(channel.close_reason(), Some(ErrorCode::Denial));
            assert_eq!(Executor::poll_ready_output(close_future), ErrorCode::Denial);
            assert_eq!(*events.borrow(), ["onClose:Denial"]);
            assert!(
                !frames
                    .borrow()
                    .iter()
                    .any(|(_, frame)| matches!(frame, Frame::Ack { id: 8, .. } | Frame::Listen)),
                "close on release must suppress captured Open and Listen: {:?}",
                frames.borrow()
            );
        } else {
            assert_eq!(*conn_in_close_hook.borrow(), [false]);
            assert_eq!(channel.connection(), Some(ConnectionId::FIRST));

            let event_log = events.borrow().clone();
            let close_pos = event_log
                .iter()
                .position(|event| event == "onClose:ClosedChannel")
                .expect("onClose:ClosedChannel must fire");
            let ack_pos = event_log
                .iter()
                .position(|event| event == "onAck")
                .expect("onAck must fire");

            assert!(
                close_pos < ack_pos,
                "old onClose must precede replacement onAck: {event_log:?}"
            );
            assert!(
                frames.borrow().iter().any(|(connection, frame)| {
                    *connection == 1
                        && matches!(frame, Frame::Message { body, .. } if body.ends_with(b"from-release"))
                }),
                "reentrant send from strategy release must flush onto replacement session: {:?}",
                frames.borrow()
            );

            // Verify fresh Session 2 serves a real request and produces a valid response.
            driver.receive_tracking(
                1,
                Frame::Message {
                    type_id: Echo::ID,
                    id: Some(1),
                    body: BinaryCodec::encode_bytes(&Echo { value: 42 }),
                },
            );
            LifecycleDriver::drain_tasks(&clock);
            assert!(
                frames.borrow().iter().any(|(connection, frame)| {
                    *connection == 1
                        && matches!(frame, Frame::ResponseEnd { id: 1, body } if *body == BinaryCodec::encode_bytes(&42u32))
                }),
                "fresh session must return valid response after strategy release: {:?}",
                frames.borrow()
            );
        }
    }
}

#[test]
fn should_protect_retirement_during_release_all_waker() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) =
        LifecycleDriver::create_transport(Rc::clone(&events), Rc::clone(&frames));
    let channel = Rc::new(
        duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap(),
    );

    channel.subscribe_ack({
        let events = Rc::clone(&events);

        move |_| events.borrow_mut().push("onAck".to_owned())
    });
    channel.subscribe_close({
        let events = Rc::clone(&events);

        move |end| {
            events
                .borrow_mut()
                .push(format!("onClose:{:?}", end.reason()));
        }
    });

    let driver = transport.driver();

    LifecycleDriver::drain_tasks(&clock);
    driver.open_calculator(7);
    LifecycleDriver::drain_tasks(&clock);

    // Send a Session 1 request and register a CallbackWaker that re-enters during release_all.
    let mut s1_reply = Box::pin(
        channel
            .send(&Confirm {
                question: "s1".into(),
            })
            .unwrap(),
    );
    let s2_reply = Rc::new(RefCell::new(None));
    let woke = Rc::new(Cell::new(false));
    let conn_in_wake = Rc::new(Cell::new(None));

    thread_local! {
        static END_WAKE: RefCell<Option<Box<dyn FnMut()>>> = RefCell::default();
    }

    END_WAKE.with(|slot| {
        let transport_for_wake = transport.clone();
        let channel = Rc::clone(&channel);
        let s2_reply = Rc::clone(&s2_reply);
        let woke = Rc::clone(&woke);
        let conn_in_wake = Rc::clone(&conn_in_wake);

        slot.replace(Some(Box::new(move || {
            woke.set(true);
            transport_for_wake.driver().open_calculator(8);
            conn_in_wake.set(Some(channel.connection().is_some()));

            let pending = channel
                .send(&Confirm {
                    question: "s2-from-wake".into(),
                })
                .expect("send from release_all waker queues for next session");

            s2_reply.replace(Some(pending));
        })));
    });

    let waker = CallbackWaker::create(|| {
        END_WAKE.with(|slot| {
            if let Some(mut action) = slot.borrow_mut().take() {
                action();
            }
        });
    });

    assert!(
        s1_reply
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    events.borrow_mut().clear();
    frames.borrow_mut().clear();

    driver.receive_calculator(
        1,
        Frame::Close {
            reason: ErrorCode::ClosedChannel.into(),
        },
    );
    LifecycleDriver::drain_tasks(&clock);

    assert!(woke.get());
    assert_eq!(conn_in_wake.get(), Some(false));
    assert_eq!(
        Executor::poll_ready_output(s1_reply),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );

    let event_log = events.borrow().clone();
    let close_pos = event_log
        .iter()
        .position(|event| event == "onClose:ClosedChannel")
        .expect("onClose:ClosedChannel must fire");
    let ack_pos = event_log
        .iter()
        .position(|event| event == "onAck")
        .expect("onAck must fire");

    assert!(
        close_pos < ack_pos,
        "old onClose must precede replacement onAck: {event_log:?}"
    );

    driver.receive_calculator(
        1,
        Frame::ResponseEnd {
            id: 0,
            body: BinaryCodec::encode_bytes(&true),
        },
    );
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(
        Executor::poll_ready_output(s2_reply.borrow_mut().take().unwrap()),
        Ok(true)
    );
}

#[test]
fn should_reject_insecure_input_before_startup() {
    use duplex_test_support::fixtures::vault_provider::{Keeper, Vault};
    use duplex_test_support::frames::Version;

    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let send_open = {
        let transport = transport.clone();

        move || {
            transport.driver().receive_slice(
                Vault::CHANNEL_ID,
                Role::Client,
                0,
                vec![Frame::Open {
                    id: 77,
                    core: Version { major: 1, minor: 0 },
                    protocol: Version {
                        major: Vault::VERSION.major,
                        minor: Vault::VERSION.minor,
                    },
                    fingerprint: Vault::VERSIONS[usize::from(Vault::VERSION.minor)].fingerprint,
                    payload: Vec::new(),
                }],
            );
        }
    };
    let (closed, record) = Recorder::create();
    let keeper = duplex_provider::Provider::<Keeper, _>::new(&transport, ChannelOptions::default());

    keeper.subscribe_close(move |end| record(end.reason()));
    transport.driver().on_schedule(send_open.clone());

    let keeper = keeper.listen().unwrap();
    let calculator =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    send_open();
    transport.driver().open_calculator(9);
    assert!(keeper.connection().is_none());
    assert!(calculator.connection().is_some());
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(*closed.borrow(), [ErrorCode::Insecure]);
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Ack { id: 9, .. })]
    ));
}

#[test]
fn should_attach_a_sibling_during_client_entropy() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let sibling = Rc::new(RefCell::new(None));

    transport.driver().set_random_hook({
        let sibling = Rc::clone(&sibling);
        let mut transport = Some(transport.clone());

        move |_| {
            let Some(transport) = transport.take() else {
                return [0; 16];
            };

            sibling.replace(Some(
                duplex_provider::Provider::<Tracker, _>::new(&transport, ChannelOptions::default())
                    .listen()
                    .unwrap(),
            ));

            [0; 16]
        }
    });

    let user = duplex_client::Client::<User, _>::new(&transport, ChannelOptions::default())
        .connect()
        .unwrap();

    transport.driver().open_tracking(3);
    LifecycleDriver::drain_tasks(&clock);
    assert!(user.close_reason().is_none());
    assert!(sibling.take().unwrap().connection().is_some());
}

#[test]
fn should_cancel_a_decision_during_open_decode() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let calculator = duplex_provider::Provider::<Calculator, _, ReentrantCodec>::new(
        &transport,
        ChannelOptions::default(),
    )
    .listen()
    .unwrap();

    ReentrantCodec::with_decode_hook({
        let calculator = calculator.clone();

        move || calculator.close(ErrorCode::ClosedChannel)
    });
    transport.driver().open_calculator(5);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(calculator.close_reason(), Some(ErrorCode::ClosedChannel));
    assert!(frames.borrow().is_empty());
}

#[test]
fn should_resume_a_prepared_ack_once() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let calculator =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default())
            .listen()
            .unwrap();

    transport.driver().set_random_hook(|driver| {
        driver.set_pressure(MAX_BUFFERED_BYTES);

        [0; 16]
    });
    transport.driver().open_calculator(5);
    LifecycleDriver::drain_tasks(&clock);
    assert!(calculator.connection().is_none());
    transport.driver().set_pressure(0);
    transport.downgrade().resume_writes();
    transport.downgrade().resume_writes();
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(transport.driver().random_calls(), 1);
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Ack { id: 5, .. })]
    ));
}

#[test]
fn should_cancel_activation_during_ack_decode() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user = duplex_client::Client::<User, _, ReentrantCodec>::new(
        &transport,
        ChannelOptions::default(),
    )
    .connect()
    .unwrap();

    LifecycleDriver::drain_tasks(&clock);
    ReentrantCodec::with_decode_hook({
        let user = user.clone();

        move || user.close(ErrorCode::ClosedChannel)
    });
    transport.driver().acknowledge_calculator(0);
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(user.close_reason(), Some(ErrorCode::ClosedChannel));
    assert!(user.connection().is_none());
}

#[test]
fn should_bind_the_link_before_a_driver_delivers_early_input() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::clone(&frames));
    let provider =
        duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default());
    let weak = provider.weak_channel();
    let activations = Rc::new(Cell::new(0));

    provider.subscribe_ack({
        let weak = weak.clone();
        let activations = Rc::clone(&activations);

        move |active| {
            assert_eq!(weak.upgrade().unwrap().connection(), Some(active.id()));
            activations.update(|count| count + 1);
        }
    });
    transport.driver().on_schedule({
        let transport = transport.clone();

        move || transport.driver().open_calculator(19)
    });

    let listener = provider.listen().unwrap();

    assert!(listener.connection().is_some());
    LifecycleDriver::drain_tasks(&clock);
    assert_eq!(activations.get(), 1);
    assert!(matches!(
        frames.borrow().as_slice(),
        [(_, Frame::Ack { id: 19, .. })]
    ));
    drop(listener);
    LifecycleDriver::drain_tasks(&clock);
    assert!(weak.upgrade().is_none());
    assert!(!transport.has_channel(Calculation::CHANNEL_ID, Role::Provider));
    assert!(matches!(
        frames.borrow().last(),
        Some((_, Frame::Close { .. }))
    ));
}

#[test]
fn should_leave_no_reservation_when_entropy_disconnects_the_transport() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let client = duplex_client::Client::<User, _>::new(&transport, ChannelOptions::default());
    let weak = client.weak_channel();

    transport.driver().set_random_hook(|driver| {
        driver.transport().handle_disconnect();

        [0; 16]
    });
    assert!(matches!(
        client.connect(),
        Err(duplex_client::ConnectError::Attach(
            duplex_channel::AttachError::TransportEnd(ErrorCode::ConnectionLoss)
        ))
    ));
    LifecycleDriver::drain_tasks(&clock);
    assert!(weak.upgrade().is_none());
    assert!(!transport.has_channel(Calculation::CHANNEL_ID, Role::Client));
}
