use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Role};
use duplex_metrics_transport::TransportMetricsExt;
use duplex_strategy_batch::MAX_BATCH_BYTES;
use duplex_test_support::fixtures::calculator_client::{Add, Sum, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, Confirm};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};
use duplex_transport::{Error, Submission, TransportEnd, TransportOptions};

use crate::support::lifecycle::{CallbackWaker, LifecycleDriver};
use crate::support::streams::StreamFixture;
use crate::support::teardown::{PanicOnDrop, TeardownFixture};
use crate::support::{CHANNEL, CalculatorFixture};

#[test]
fn should_end_the_other_endpoints_when_the_first_close_callback_panics() {
    for options in TeardownFixture::create_configurations() {
        let (transport, _clock, first, second) = TeardownFixture::create_sessions(options);
        let mut port = None;
        let mut relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Client, |task_port| {
                port = Some(task_port);
            });
        let (_sender, mut receiver) = port.unwrap().split();
        let ends = Rc::new(RefCell::new(Vec::new()));

        first.subscribe_close(|_| panic!("first"));
        first.subscribe_close({
            let ends = Rc::clone(&ends);

            move |end| ends.borrow_mut().push(("same channel", end.reason()))
        });
        second.subscribe_close({
            let ends = Rc::clone(&ends);

            move |end| {
                ends.borrow_mut().push(("sibling", end.reason()));
                panic!("second");
            }
        });
        assert!(Executor::poll(&mut relay).is_pending());

        let weak = transport.downgrade();
        let payload = TeardownFixture::catch(|| weak.handle_disconnect());

        TeardownFixture::assert_message(&*payload, "first");
        assert_eq!(
            ends.take(),
            [
                ("same channel", ErrorCode::ConnectionLoss),
                ("sibling", ErrorCode::ConnectionLoss)
            ]
        );
        assert_eq!(first.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(Executor::poll(&mut relay).is_ready());
        assert_eq!(
            Executor::poll(&mut Box::pin(receiver.receive())).map(|batch| batch.is_some()),
            Poll::Ready(false)
        );
        TeardownFixture::assert_monitoring(&transport, &second);
        // The end is complete, so later calls neither notify nor panic again.
        weak.handle_disconnect_with_reason(ErrorCode::Overload);
        second.close(ErrorCode::Overload);
        assert_eq!(ends.take(), []);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
    }
}

#[test]
fn should_use_the_transport_reason_when_a_panicking_callback_closes_a_sibling() {
    for drops in [false, true] {
        for options in TeardownFixture::create_configurations() {
            let (transport, _clock, first, second) = TeardownFixture::create_sessions(options);
            let ends = Rc::new(RefCell::new(Vec::new()));

            second.subscribe_close({
                let ends = Rc::clone(&ends);

                move |end| {
                    ends.borrow_mut().push(end.reason());
                    panic!("nested");
                }
            });

            let slot = Rc::new(RefCell::new(Some(second)));

            first.subscribe_close({
                let slot = Rc::clone(&slot);

                move |_| {
                    if drops {
                        // Drops during unwinding, where a second escaping panic would abort.
                        let _second = slot.take();

                        panic!("first");
                    }

                    let result = catch_unwind(AssertUnwindSafe(|| {
                        slot.borrow().as_ref().unwrap().close(ErrorCode::Overload);
                    }));

                    TeardownFixture::assert_message(&*result.unwrap_err(), "nested");
                    panic!("first");
                }
            });

            let weak = transport.downgrade();
            let payload = TeardownFixture::catch(|| weak.handle_disconnect());

            TeardownFixture::assert_message(&*payload, "first");
            assert_eq!(ends.take(), [ErrorCode::ConnectionLoss]);
            if let Some(second) = slot.take() {
                TeardownFixture::assert_monitoring(&transport, &second);
            }
        }
    }
}

#[test]
fn should_close_every_channel_when_a_callback_of_close_all_panics() {
    let (transport, _clock, first, second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    first.subscribe_close(|_| panic!("first"));

    let payload = TeardownFixture::catch(|| transport.close_all(ErrorCode::Denial));

    TeardownFixture::assert_message(&*payload, "first");
    assert_eq!(first.close_reason(), Some(ErrorCode::Denial));
    assert_eq!(second.close_reason(), Some(ErrorCode::Denial));
    assert_eq!(transport.end_reason(), None);
}

#[test]
fn should_detach_a_dropped_channel_when_its_close_callback_panics() {
    let (transport, _clock, first, _second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    first.subscribe_close(|_| panic!("first"));

    let payload = TeardownFixture::catch(|| drop(first));

    TeardownFixture::assert_message(&*payload, "first");
    assert!(!transport.has_channel(CHANNEL, Role::Provider));
}

#[test]
fn should_keep_the_original_panic_when_a_channel_drops_during_unwinding() {
    let (transport, _clock, first, second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    first.subscribe_close(|_| panic!("callback"));

    let payload = TeardownFixture::catch(move || {
        let _first = first;

        panic!("original");
    });

    TeardownFixture::assert_message(&*payload, "original");
    assert!(!transport.has_channel(CHANNEL, Role::Provider));
    assert_eq!(second.close_reason(), None);
}

#[test]
fn should_contain_a_later_payload_that_panics_when_dropped() {
    let (transport, _clock, first, second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    first.subscribe_close(|_| panic!("first"));
    second.subscribe_close(|_| panic_any(PanicOnDrop));

    let payload = TeardownFixture::catch(|| transport.downgrade().handle_disconnect());

    TeardownFixture::assert_message(&*payload, "first");
    assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_notify_close_futures_and_handlers_after_a_close_waker_panics() {
    for reason in [ErrorCode::Denial, ErrorCode::ConnectionLoss] {
        let (transport, _clock, first, _second) =
            TeardownFixture::create_sessions(TransportOptions::new());
        let mut closed = pin!(first.close_event());
        let mut sibling = first.close_event();
        let waker = CallbackWaker::create(|| panic!("close waker"));
        let (ends, record) = Recorder::create();

        assert!(
            closed
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
        assert!(Executor::poll(&mut sibling).is_pending());
        first.subscribe_close(move |end| {
            record(end.reason());
            panic!("close handler");
        });

        let payload = TeardownFixture::catch(|| {
            if reason == ErrorCode::ConnectionLoss {
                transport.downgrade().handle_disconnect();
            } else {
                first.close(reason);
            }
        });

        TeardownFixture::assert_message(&*payload, "close waker");
        assert_eq!(Executor::poll(&mut sibling), Poll::Ready(reason));
        assert_eq!(Executor::poll(&mut closed), Poll::Ready(reason));
        assert_eq!(ends.take(), [reason]);
    }
}

#[test]
fn should_detach_and_notify_close_when_flushing_panics() {
    let (transport, _clock, first, second) =
        TeardownFixture::create_sessions(TransportOptions::new());
    let mut closed = first.close_event();
    let (ends, record) = Recorder::create();

    first.subscribe_close(move |end| record(end.reason()));
    transport.driver().set_submit_hook(|_, _| panic!("flush"));

    let payload = TeardownFixture::catch(|| first.close(ErrorCode::Denial));

    TeardownFixture::assert_message(&*payload, "flush");
    assert_eq!(Executor::poll(&mut closed), Poll::Ready(ErrorCode::Denial));
    assert_eq!(ends.take(), [ErrorCode::Denial]);
    assert!(!transport.has_channel(CHANNEL, Role::Provider));
    assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
}

#[test]
fn should_end_the_transport_without_a_retry_when_submission_panics() {
    for options in TeardownFixture::create_configurations() {
        let (transport, clock, first, second) = TeardownFixture::create_sessions(options);
        let _response = first
            .send(&Confirm {
                question: "ok?".into(),
            })
            .unwrap();

        second.subscribe_close(|_| panic!("close handler"));
        transport.driver().set_submit_hook(|_, _| panic!("submit"));

        let payload = TeardownFixture::catch(|| LifecycleDriver::drain_tasks(&clock));
        let sequence = transport.driver().sequence();

        TeardownFixture::assert_message(&*payload, "submit");
        assert_eq!(
            transport.end_details(),
            Some(TransportEnd {
                reason: ErrorCode::ConnectionLoss,
                failure: None,
            })
        );
        assert_eq!(transport.driver().end_calls(), 1);
        assert_eq!(first.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(
            Executor::poll(&mut pin!(transport.drain())),
            Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
        );
        TeardownFixture::assert_monitoring(&transport, &second);
        if let Some(reader) = transport.metrics() {
            assert_eq!(reader.read().submission_failures, Some(0));
        }

        transport.downgrade().resume_writes();
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(transport.driver().sequence(), sequence);
    }
}

#[test]
fn should_wake_every_drain_after_drain_wakers_panic() {
    for disconnects in [false, true] {
        let (transport, _clock, first, _second) =
            TeardownFixture::create_sessions(TransportOptions::new());

        transport
            .driver()
            .set_submit_hook(|_, _| Submission::Pending);
        first.close(ErrorCode::Denial);

        let mut drains = [(); 3].map(|()| Box::pin(transport.drain()));
        let wakes = Arc::new(AtomicUsize::new(0));
        let waker = CallbackWaker::create({
            let wakes = Arc::clone(&wakes);

            move || match wakes.fetch_add(1, Ordering::Relaxed) {
                0 => panic!("first drain"),
                1 => panic!("second drain"),
                _ => {}
            }
        });

        for drain in &mut drains {
            assert!(
                drain
                    .as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending()
            );
        }

        let weak = transport.downgrade();
        let payload = TeardownFixture::catch(|| {
            if disconnects {
                weak.handle_disconnect();
            } else {
                weak.complete_write(transport.driver().sequence());
            }
        });
        let result = if disconnects {
            Err(Error::ChannelEnd(ErrorCode::ConnectionLoss))
        } else {
            Ok(())
        };

        TeardownFixture::assert_message(&*payload, "first drain");
        assert_eq!(wakes.load(Ordering::Relaxed), 3);
        for mut drain in drains {
            assert_eq!(Executor::poll(&mut drain), Poll::Ready(result.clone()));
        }
    }
}

#[test]
fn should_submit_the_next_record_after_a_drain_waker_panics_on_completion() {
    let (transport, _clock, first, second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    transport
        .driver()
        .set_submit_hook(|_, _| Submission::Pending);
    first.close(ErrorCode::Denial);
    second.close(ErrorCode::Denial);

    let sequence = transport.driver().sequence();
    let mut drain = pin!(transport.drain());
    let waker = CallbackWaker::create(|| panic!("drain waker"));

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let weak = transport.downgrade();
    let payload = TeardownFixture::catch(|| weak.complete_write(sequence));

    TeardownFixture::assert_message(&*payload, "drain waker");
    assert_eq!(transport.driver().sequence(), sequence + 1);
    assert!(Executor::poll(&mut drain).is_pending());
    weak.complete_write(sequence + 1);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_submit_the_remaining_records_after_a_drain_waker_panics_during_a_flush() {
    let (transport, clock, first, _second) =
        TeardownFixture::create_sessions(TransportOptions::new());

    transport.driver().set_writable(false);

    let _response = first
        .send(&Confirm {
            question: "?".repeat(2 * MAX_BATCH_BYTES).into(),
        })
        .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let sequence = transport.driver().sequence();
    let mut drain = pin!(transport.drain());
    let waker = CallbackWaker::create(|| panic!("drain waker"));

    assert!(
        drain
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    transport.driver().set_writable(true);

    let payload = TeardownFixture::catch(|| transport.downgrade().resume_writes());

    TeardownFixture::assert_message(&*payload, "drain waker");
    LifecycleDriver::drain_tasks(&clock);
    assert!(transport.driver().sequence() > sequence + 1);
    assert_eq!(Executor::poll(&mut drain), Poll::Ready(Ok(())));
}

#[test]
fn should_wake_all_responses_and_close_the_peer_after_a_response_waker_panics() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let mut first = pin!(user.send(&Add { a: 1, b: 2 }).unwrap());
    let mut second = pin!(user.send(&Add { a: 3, b: 4 }).unwrap());
    let wakes = Arc::new(AtomicUsize::new(0));
    let waker = CallbackWaker::create({
        let wakes = Arc::clone(&wakes);

        move || match wakes.fetch_add(1, Ordering::Relaxed) {
            0 => panic!("first response"),
            _ => panic!("second response"),
        }
    });
    let mut context = Context::from_waker(&waker);
    let (ends, record) = Recorder::create();

    assert!(first.as_mut().poll(&mut context).is_pending());
    assert!(second.as_mut().poll(&mut context).is_pending());
    calculator.subscribe_close(move |end| record(end.reason()));

    let payload = TeardownFixture::catch(|| user.close(ErrorCode::Denial));

    TeardownFixture::assert_message(&*payload, "first response");
    queue.deliver();
    assert_eq!(calculator.connection(), None);
    assert_eq!(ends.take(), [ErrorCode::Denial]);
    assert_eq!(wakes.load(Ordering::Relaxed), 2);
    for mut response in [first, second] {
        assert_eq!(
            Executor::poll(&mut response),
            Poll::Ready(Err(Error::ChannelEnd(ErrorCode::Denial)))
        );
    }
}

#[test]
fn should_defer_open_until_close_handlers_finish_after_a_response_waker_panics() {
    let (transport, _clock, first, _second) =
        TeardownFixture::create_sessions(TransportOptions::new());
    let request = Confirm {
        question: "ok?".into(),
    };
    let mut response = pin!(first.send(&request).unwrap());
    let waker = CallbackWaker::create(|| panic!("response"));
    let (events, record) = Recorder::create();

    assert!(
        response
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    first.subscribe_close({
        let transport = transport.clone();
        let record = record.clone();

        move |end| {
            if end.reason() == ErrorCode::Denial {
                transport.driver().open_calculator(8);
                record("close");
                panic!("close handler");
            }
        }
    });
    first.subscribe_ack(move |_| record("ack"));

    let payload = TeardownFixture::catch(|| {
        transport.driver().receive_calculator(
            1,
            Frame::Close {
                reason: ErrorCode::Denial.into(),
            },
        );
    });

    TeardownFixture::assert_message(&*payload, "response");
    assert_eq!(events.take(), ["close", "ack"]);
    assert!(first.connection().is_some());
    assert_eq!(first.close_reason(), None);
}

#[test]
fn should_dispatch_a_queued_remote_close_after_an_input_waker_panics() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let requests = StreamFixture::store_sum_exchanges(&calculator);
    let records = CalculatorFixture::create_log_recorder(&calculator);
    let (_terms, _sum) = user.send(&Sum {}).unwrap();

    queue.deliver();

    let (mut stream, _responder) = requests.borrow_mut().pop().unwrap();
    let mut item = pin!(stream.next());
    let waker = CallbackWaker::create(|| panic!("input"));

    assert!(
        item.as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    calculator.subscribe_close({
        let records = Rc::clone(&records);

        move |end| records.borrow_mut().push(format!("{:?}", end.reason()))
    });
    user.send(&CalculatorFixture::create_log("message"))
        .unwrap();
    user.close(ErrorCode::Denial);

    let payload = TeardownFixture::catch(|| {
        queue.step();
    });

    TeardownFixture::assert_message(&*payload, "input");
    queue.deliver();
    assert_eq!(records.take(), ["message", "Denial"]);
    assert_eq!(calculator.connection(), None);
}

#[test]
fn should_report_the_close_when_a_response_waker_panics() {
    let (transport, clock) = LifecycleDriver::create_transport(Rc::default(), Rc::default());
    let user =
        duplex_client::Client::<User, _>::new(&transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();

    LifecycleDriver::drain_tasks(&clock);

    let ends = Rc::new(RefCell::new(Vec::new()));

    user.subscribe_close({
        let ends = Rc::clone(&ends);

        move |end| {
            ends.borrow_mut().push(end.reason());
            panic!("callback");
        }
    });

    let mut response = pin!(user.send(&Add { a: 1, b: 2 }).unwrap());
    let waker = CallbackWaker::create(|| panic!("waker"));

    assert!(
        response
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let mut closed = pin!(user.close_event());

    assert!(Executor::poll(&mut closed).is_pending());

    let payload = TeardownFixture::catch(|| transport.downgrade().handle_disconnect());

    TeardownFixture::assert_message(&*payload, "waker");
    assert_eq!(ends.take(), [ErrorCode::ConnectionLoss]);
    assert_eq!(
        Executor::poll(&mut closed),
        Poll::Ready(ErrorCode::ConnectionLoss)
    );
    assert!(!transport.has_channel(CHANNEL, Role::Client));
}

#[test]
fn should_notify_driver_end_once_even_when_handle_end_panics_or_reenters() {
    for options in TeardownFixture::create_configurations() {
        let (transport, _clock, first, second) = TeardownFixture::create_sessions(options);
        let order = Rc::new(RefCell::new(Vec::new()));
        let weak = transport.downgrade();

        transport.driver().set_end_hook({
            let order = Rc::clone(&order);
            let weak = weak.clone();

            move || {
                order.borrow_mut().push("driver");
                weak.handle_disconnect_with_reason(ErrorCode::Overload);
                panic!("driver end");
            }
        });
        first.subscribe_close({
            let order = Rc::clone(&order);

            move |_| {
                order.borrow_mut().push("first");
                panic!("first close");
            }
        });
        second.subscribe_close({
            let order = Rc::clone(&order);

            move |_| order.borrow_mut().push("second")
        });

        let payload = TeardownFixture::catch(|| weak.handle_disconnect());

        TeardownFixture::assert_message(&*payload, "driver end");
        assert_eq!(transport.driver().end_calls(), 1);
        assert_eq!(order.take(), ["driver", "first", "second"]);
        assert_eq!(first.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
        TeardownFixture::assert_monitoring(&transport, &second);

        weak.handle_disconnect_with_reason(ErrorCode::Overload);
        assert_eq!(transport.driver().end_calls(), 1);
    }
}

#[test]
fn should_still_notify_driver_end_when_a_drain_waker_panics_first() {
    for options in TeardownFixture::create_configurations() {
        let (transport, _clock, first, second) = TeardownFixture::create_sessions(options);

        transport
            .driver()
            .set_submit_hook(|_, _| Submission::Pending);
        first.close(ErrorCode::ClosedChannel);

        let mut drain = pin!(transport.drain());
        let waker = CallbackWaker::create(|| panic!("drain waker"));

        assert!(
            drain
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );

        let payload = TeardownFixture::catch(|| transport.downgrade().handle_disconnect());

        TeardownFixture::assert_message(&*payload, "drain waker");
        assert_eq!(transport.driver().end_calls(), 1);
        assert_eq!(second.close_reason(), Some(ErrorCode::ConnectionLoss));
    }
}
