use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::Role;
use duplex_provider_strategy::{Delivery as _, Sender as _};
use duplex_strategy_snapshot::{Proposal, SnapshotStrategy};
use duplex_test_support::Recorder;
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Add, Calculation, Calculator};
use duplex_test_support::fixtures::tracking_provider::{Location, Notice, Point, Status};
use duplex_test_support::future::Executor;
use duplex_transport::{DeliveryStatus, RecordCapacity};

use crate::support::CalculatorFixture;
use crate::support::advance::AdvanceQueue;
use crate::support::delivery::DeliveryFixture;
use crate::support::lifecycle::MAX_BUFFERED_BYTES;
use crate::support::scheduling::DeliveryDriver;
use crate::support::sequence::Sequence;
use crate::support::strategy::{FirstValue, ManualExpiry};

#[test]
fn should_preserve_snapshot_order_across_message_types_during_a_write() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let updates = tracker.sender().unwrap();
    let first = Notice {
        text: "first".into(),
    };
    let location = Location {
        at: Point { x: 1, y: 2 },
        entity_id: 1,
    };
    let next = Notice {
        text: "next".into(),
    };
    let replacement = DeliveryDriver::create_status(1, "new");
    let expected = [
        BinaryCodec::encode_bytes(&first),
        BinaryCodec::encode_bytes(&location),
        BinaryCodec::encode_bytes(&next),
        BinaryCodec::encode_bytes(&replacement),
    ];

    updates
        .bind_delivery::<Location, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    tracker.send(&first).unwrap();
    updates.submit(&location).unwrap();
    updates
        .submit(&DeliveryDriver::create_status(1, "old"))
        .unwrap();
    updates.flush_delivery().unwrap();
    driver.on_submit.replace(Some(Box::new(move || {
        tracker.send(&next).unwrap();
        assert_eq!(
            tracker.sender().unwrap().submit(&replacement).unwrap(),
            DeliveryStatus::Replaced
        );
    })));
    driver.clock.run_tasks();
    assert_eq!(*driver.messages.borrow(), expected);
}

#[test]
fn should_advance_again_after_an_ordered_write_and_partial_selection() {
    for sibling in [false, true] {
        let (tracker, transport) = DeliveryDriver::connect(None);
        let driver = transport.driver();
        let sender = tracker.clone();
        let notice = Notice {
            text: "ordered".into(),
        };
        let mut expected = vec![BinaryCodec::encode_bytes(&notice)];

        transport
            .register_strategy(AdvanceQueue::new(move || sender.send(&notice).unwrap()))
            .unwrap();

        let updates = tracker.sender().unwrap();

        updates.bind_delivery::<Location, AdvanceQueue>(()).unwrap();
        for entity_id in 1..=2 {
            let location = Location {
                at: Point { x: 0, y: 0 },
                entity_id,
            };

            expected.push(BinaryCodec::encode_bytes(&location));
            updates.submit(&location).unwrap();
        }

        if sibling {
            updates
                .submit(&DeliveryDriver::create_status(1, "pending"))
                .unwrap();
        }

        driver.clock.advance(10);
        assert_eq!(transport.delivery_stats::<AdvanceQueue>().unwrap(), Some(1));
        assert_eq!(*driver.messages.borrow(), expected[..2]);
        driver.clock.advance(0);
        assert_eq!(*driver.messages.borrow(), expected);
        driver.clock.advance(50);
        assert_eq!(transport.delivery_stats::<AdvanceQueue>().unwrap(), Some(2));
        assert_eq!(driver.clock.wakeups.get(), 2);

        if sibling {
            driver.clock.assert_delays(&[10, 90, 0, 90]);
            driver.clock.advance(40);
            assert_eq!(driver.clock.wakeups.get(), 3);
            assert_eq!(transport.delivery_stats::<AdvanceQueue>().unwrap(), Some(2));
        } else {
            driver.clock.assert_delays(&[10, 0]);
        }
    }
}

#[test]
fn should_process_a_deadline_changed_by_the_final_selection() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let sender = tracker.clone();
    let mut strategy = AdvanceQueue::new(move || {
        sender
            .send(&Notice {
                text: "ordered".into(),
            })
            .unwrap();
    });

    strategy.selection_deadline = Duration::ZERO;
    transport.register_strategy(strategy).unwrap();

    let updates = tracker.sender().unwrap();

    updates.bind_delivery::<Location, AdvanceQueue>(()).unwrap();
    updates
        .submit(&Location {
            at: Point { x: 0, y: 0 },
            entity_id: 1,
        })
        .unwrap();
    driver.clock.advance(10);
    driver.clock.advance(0);
    assert_eq!(transport.delivery_stats::<AdvanceQueue>().unwrap(), Some(2));
    driver.clock.assert_delays(&[10, 0]);
}

#[test]
fn should_suppress_a_panicked_advance_after_partial_selection() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    transport
        .register_strategy(AdvanceQueue::new(|| panic!("advance")))
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates.bind_delivery::<Location, AdvanceQueue>(()).unwrap();
    for entity_id in 1..=2 {
        updates
            .submit(&Location {
                at: Point { x: 0, y: 0 },
                entity_id,
            })
            .unwrap();
    }

    let failure = catch_unwind(AssertUnwindSafe(|| driver.clock.advance(10))).unwrap_err();

    assert_eq!(failure.downcast_ref::<&str>(), Some(&"advance"));
    driver.clock.run_tasks();
    driver.clock.advance(50);
    assert_eq!(driver.messages.borrow().len(), 1);
    assert_eq!(transport.delivery_stats::<AdvanceQueue>().unwrap(), Some(1));
    driver.clock.assert_delays(&[10]);
}

#[test]
fn should_not_repeat_an_overdue_deadline_when_time_passes_before_the_flush() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let mut sender = Some(tracker.clone());
    let clock = driver.clock.clone();
    let strategy = FirstValue::with_deadline(Duration::from_millis(5)).with_advance(move || {
        let channel = sender
            .take()
            .expect("advance repeated during its own flush");

        clock.elapse_without_callbacks(1);
        channel
            .send(&Notice {
                text: "ordered".into(),
            })
            .unwrap();
    });

    transport.register_strategy(strategy).unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.clock.advance(6);
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.assert_delays(&[5, 94]);
}

#[test]
fn should_keep_sibling_deadlines_after_an_advance_panics() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let strategy =
        FirstValue::with_deadline(Duration::from_millis(5)).with_advance(|| panic!("advance"));

    transport.register_strategy(strategy).unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();

    let failure = catch_unwind(AssertUnwindSafe(|| driver.clock.advance(5))).unwrap_err();

    assert_eq!(failure.downcast_ref::<&str>(), Some(&"advance"));
    driver.clock.assert_delays(&[5, 95]);
    driver.clock.advance(95);
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .expired,
        1
    );
}

#[test]
fn should_expire_an_unready_frame_once_during_ordered_flushes() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let notice = Notice {
        text: "ordered".into(),
    };
    let stats = || transport.delivery_stats::<ManualExpiry>().unwrap().unwrap();

    transport
        .register_strategy(ManualExpiry::default())
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates.bind_delivery::<Location, ManualExpiry>(()).unwrap();
    updates
        .submit(&Location {
            at: Point { x: 0, y: 0 },
            entity_id: 1,
        })
        .unwrap();
    driver.clock.advance(5);
    assert_eq!(stats(), (vec![Duration::from_millis(5)], true));
    driver.clock.advance(95);
    tracker.send(&notice).unwrap();
    driver.clock.run_tasks();
    assert_eq!(
        stats(),
        (
            vec![Duration::from_millis(5), Duration::from_millis(100)],
            false
        )
    );

    driver.bytes.set(MAX_BUFFERED_BYTES - 1);
    tracker.send(&notice).unwrap();
    driver.clock.run_tasks();
    assert_eq!(stats().0.len(), 2);
    assert_eq!(
        *driver.messages.borrow(),
        [
            BinaryCodec::encode_bytes(&notice),
            BinaryCodec::encode_bytes(&notice)
        ]
    );
    driver.clock.assert_delays(&[5]);
}

#[test]
fn should_expire_before_submitting_at_the_deadline() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let old = DeliveryDriver::create_status(1, "old");
    let other = DeliveryDriver::create_status(2, "two");
    let new = DeliveryDriver::create_status(1, "new");

    let updates = tracker.sender().unwrap();

    updates.submit(&old).unwrap();
    driver.clock.elapse_without_callbacks(20);
    updates.submit(&other).unwrap();

    let charge = transport
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap()
        .pending_bytes;

    driver.bytes.set(MAX_BUFFERED_BYTES);
    updates.flush_delivery().unwrap();
    driver.clock.run_tasks();
    assert!(driver.messages.borrow().is_empty());
    driver.clock.elapse_without_callbacks(80);
    driver.bytes.set(MAX_BUFFERED_BYTES - charge);
    assert_eq!(updates.submit(&new).unwrap(), DeliveryStatus::Stored);

    let stats = transport
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap();

    assert_eq!((stats.expired, stats.pending_bytes), (1, charge));
    driver.bytes.set(0);
    updates.flush_delivery().unwrap();
    driver.clock.run_tasks();
    assert_eq!(
        *driver.messages.borrow(),
        [
            BinaryCodec::encode_bytes(&other),
            BinaryCodec::encode_bytes(&new)
        ]
    );
}

#[test]
fn should_preserve_future_deadlines_after_an_overdue_strategy() {
    let (tracker, transport) = DeliveryDriver::connect(Some(Duration::from_millis(40)));
    let driver = transport.driver();

    transport
        .register_strategy(FirstValue::with_deadline(Duration::from_millis(5)))
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.clock.advance(5);
    driver.clock.assert_delays(&[5, 35]);
    assert_eq!(driver.clock.wakeups.get(), 1);
    driver.clock.advance(35);
    assert_eq!(driver.clock.wakeups.get(), 2);
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed,
        1
    );
}

#[test]
fn should_resume_delivery_on_notification_without_a_waiting_writer() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    driver.notifies.set(true);

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    updates.flush_delivery().unwrap();
    driver.clock.run_tasks();
    assert!(driver.messages.borrow().is_empty());
    driver.bytes.set(0);
    transport.downgrade().resume_writes();
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.assert_delays(&[100]);
}

#[test]
fn should_poll_for_delivery_without_a_waiting_writer() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    updates.flush_delivery().unwrap();
    driver.clock.advance(10);
    assert!(driver.messages.borrow().is_empty());
    driver.bytes.set(0);
    driver.clock.advance(10);
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.advance(100);
    assert_eq!(driver.clock.wakeups.get(), 2);
}

#[test]
fn should_resume_a_blocked_record_before_the_waiting_snapshot() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let updates = tracker.sender().unwrap();
    let notice = Notice {
        text: "first".into(),
    };
    let status = DeliveryDriver::create_status(1, "second");

    driver.capacity.set(Some(RecordCapacity {
        available: 0,
        limit: MAX_BUFFERED_BYTES,
    }));
    tracker.send(&notice).unwrap();
    driver.clock.run_tasks();
    updates.submit(&status).unwrap();
    updates.flush_delivery().unwrap();
    driver.clock.advance(10);
    assert!(driver.messages.borrow().is_empty());
    assert_eq!(driver.clock.wakeups.get(), 1);
    driver.capacity.set(None);
    driver.clock.advance(10);
    driver.clock.advance(100);
    assert_eq!(driver.clock.wakeups.get(), 2);
    assert_eq!(
        *driver.messages.borrow(),
        [
            BinaryCodec::encode_bytes(&notice),
            BinaryCodec::encode_bytes(&status)
        ]
    );
}

#[test]
fn should_cancel_a_capacity_retry_when_disconnected_during_scheduling() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let updates = tracker.sender().unwrap();
    let weak = transport.downgrade();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    driver
        .clock
        .on_timeout
        .set(Some(Box::new(move || weak.handle_disconnect())));
    updates.flush_delivery().unwrap();
    driver.clock.assert_delays(&[100, 10]);
    driver.clock.advance(100);
    assert_eq!(driver.clock.wakeups.get(), 0);
    assert!(driver.messages.borrow().is_empty());
}

#[test]
fn should_keep_one_retry_when_the_scheduler_resumes_a_blocked_delivery() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let updates = tracker.sender().unwrap();
    let weak = transport.downgrade();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    driver
        .clock
        .on_timeout
        .set(Some(Box::new(move || weak.resume_writes())));
    updates.flush_delivery().unwrap();
    driver.clock.assert_delays(&[100, 10, 10]);
    driver.bytes.set(0);
    driver.clock.advance(100);
    assert_eq!(driver.clock.wakeups.get(), 1);
    assert_eq!(driver.messages.borrow().len(), 1);
}

#[test]
fn should_share_capacity_polling_with_a_waiting_writer() {
    for notifies in [false, true] {
        let (tracker, transport) = DeliveryDriver::connect(None);
        let driver = transport.driver();

        driver.notifies.set(notifies);

        let calculator = duplex_provider::Provider::<Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let (responses, record) = Recorder::create();

        calculator.handle(move |_: Add, responder, _| record(responder));
        DeliveryDriver::open::<Calculation>(&transport);
        transport.downgrade().receive(
            CalculatorFixture::create_batch(
                Role::Client,
                1,
                vec![CalculatorFixture::create_add_request(1, 1, 2)],
            )
            .encode(),
        );
        driver.clock.run_tasks();

        let responder = responses.borrow_mut().pop().unwrap();

        let updates = tracker.sender().unwrap();

        updates
            .submit(&DeliveryDriver::create_status(1, "one"))
            .unwrap();
        driver.bytes.set(MAX_BUFFERED_BYTES);

        let mut response = pin!(responder.respond_with(|| 3));

        assert!(Executor::poll(&mut response).is_pending());
        updates.flush_delivery().unwrap();
        driver
            .clock
            .assert_delays(if notifies { &[100] } else { &[100, 10] });
        driver.clock.advance(10);
        assert_eq!(driver.clock.wakeups.get(), usize::from(!notifies));
        assert!(driver.messages.borrow().is_empty());
        driver.bytes.set(0);
        if notifies {
            transport.downgrade().resume_writes();
        }

        driver.clock.advance(10);
        assert_eq!(driver.messages.borrow().len(), 1);
        assert_eq!(
            Executor::poll(&mut response),
            std::task::Poll::Ready(Ok(()))
        );
        driver.clock.advance(100);
        assert_eq!(driver.clock.wakeups.get(), if notifies { 0 } else { 2 });
    }
}

#[test]
fn should_preserve_flush_and_expiry_timers_under_pressure() {
    let (tracker, transport) = DeliveryDriver::connect(Some(Duration::from_millis(40)));
    let driver = transport.driver();

    driver.notifies.set(true);

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    driver.clock.advance(40);
    driver.clock.assert_delays(&[40, 60]);
    driver.clock.advance(60);
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .expired,
        1
    );
    assert_eq!(driver.clock.wakeups.get(), 2);
    assert!(driver.messages.borrow().is_empty());
}

#[test]
fn should_stop_polling_when_the_driver_guarantees_a_notification() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    updates.flush_delivery().unwrap();
    driver.clock.advance(10);
    assert_eq!(driver.clock.wakeups.get(), 1);
    driver.notifies.set(true);
    transport.downgrade().resume_writes();
    driver.clock.advance(30);
    assert_eq!(driver.clock.wakeups.get(), 1);
    driver.bytes.set(0);
    transport.downgrade().resume_writes();
    assert_eq!(driver.messages.borrow().len(), 1);
}

#[test]
fn should_reject_the_submission_if_advance_disconnects_the_transport() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let weak = transport.downgrade();
    let strategy = FirstValue::with_deadline(Duration::from_millis(5))
        .with_advance(move || weak.handle_disconnect());

    transport.register_strategy(strategy).unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.clock.elapse_without_callbacks(5);
    assert!(matches!(
        updates.submit(&DeliveryDriver::create_status(1, "two")),
        Err(duplex_transport::Error::Unavailable)
    ));
    assert!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .is_none()
    );
    driver.clock.advance(100);
    assert_eq!(driver.clock.wakeups.get(), 0);
}

#[test]
fn should_preserve_an_immediate_update_during_driver_submission() {
    let (tracker, transport) =
        DeliveryDriver::connect_with_policy(None, |update| Proposal::Insert {
            deadline: Some(update.now + Duration::from_millis(if update.key == 1 { 5 } else { 0 })),
            expires: update.now + update.max_age,
        });
    let driver = transport.driver();
    let first = DeliveryDriver::create_status(1, "one");
    let second = DeliveryDriver::create_status(2, "two");
    let expected = [
        BinaryCodec::encode_bytes(&first),
        BinaryCodec::encode_bytes(&second),
    ];
    let channel = tracker.clone();

    driver.on_submit.replace(Some(Box::new(move || {
        assert_eq!(
            channel.sender().unwrap().submit(&second).unwrap(),
            DeliveryStatus::Stored
        );
    })));

    let updates = tracker.sender().unwrap();

    updates.submit(&first).unwrap();
    driver.clock.advance(5);
    driver.clock.advance(0);
    assert_eq!(*driver.messages.borrow(), expected);
    driver.clock.assert_delays(&[5, 95, 0, 100]);
}

#[test]
fn should_send_every_selected_frame_before_a_write_from_the_strategy() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();
    let updates = tracker.sender().unwrap();
    let notice = Notice {
        text: "next".into(),
    };
    let locations = [1, 200, 300].map(|entity_id| Location {
        at: Point { x: 1, y: 2 },
        entity_id,
    });
    let expected = [
        BinaryCodec::encode_bytes(&locations[0]),
        BinaryCodec::encode_bytes(&locations[1]),
        BinaryCodec::encode_bytes(&notice),
        BinaryCodec::encode_bytes(&locations[2]),
    ];

    transport
        .register_strategy(Sequence::on_accept(move |remaining| {
            if remaining == 1 {
                tracker.send(&notice).unwrap();
            }
        }))
        .unwrap();
    updates.bind_delivery::<Location, Sequence>(()).unwrap();
    for location in &locations {
        updates.submit(location).unwrap();
    }

    driver.clock.run_tasks();
    driver.clock.advance(0);
    assert_eq!(*driver.messages.borrow(), expected);
}

#[test]
fn should_process_a_deadline_created_by_selection() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    transport.register_strategy(Sequence::default()).unwrap();

    let updates = tracker.sender().unwrap();

    updates.bind_delivery::<Location, Sequence>(()).unwrap();
    for entity_id in 1..=2 {
        updates
            .submit(&Location {
                at: Point { x: 0, y: 0 },
                entity_id,
            })
            .unwrap();
    }

    driver.clock.run_tasks();
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.advance(0);
    assert_eq!(driver.messages.borrow().len(), 2);
    driver.clock.assert_delays(&[0]);
}

#[test]
fn should_rotate_ready_strategies_after_a_stale_deadline() {
    let (tracker, transport) = DeliveryDriver::connect(Some(Duration::from_millis(40)));
    let driver = transport.driver();
    let status = DeliveryDriver::create_status(1, "one");
    let location = Location {
        at: Point { x: 0, y: 0 },
        entity_id: 2,
    };

    transport
        .register_strategy(FirstValue::with_deadline(Duration::from_millis(5)))
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates.bind_delivery::<Location, FirstValue>(80).unwrap();
    driver.notifies.set(true);
    updates.submit(&status).unwrap();
    updates.submit(&location).unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    driver.clock.run_tasks();
    driver.clock.advance(5);
    driver.clock.advance(35);
    driver.clock.assert_delays(&[5, 35, 60]);
    assert!(driver.messages.borrow().is_empty());
    driver.bytes.set(0);
    transport.downgrade().resume_writes();
    driver.clock.run_tasks();
    assert_eq!(
        *driver.messages.borrow(),
        [
            BinaryCodec::encode_bytes(&status),
            BinaryCodec::encode_bytes(&location)
        ]
    );
    driver.clock.advance(100);
    assert_eq!(
        transport.delivery_stats::<FirstValue>().unwrap().unwrap().0,
        1
    );
}

#[test]
fn should_poll_through_a_non_notifying_writable_transition() {
    let (tracker, transport) = DeliveryDriver::connect(None);
    let driver = transport.driver();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.bytes.set(MAX_BUFFERED_BYTES);
    updates.flush_delivery().unwrap();
    driver.is_stalled.set(true);
    driver.clock.advance(10);
    assert!(driver.messages.borrow().is_empty());
    driver.bytes.set(0);
    driver.is_stalled.set(false);
    driver.clock.advance(10);
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.assert_delays(&[100, 10, 10]);
}

#[test]
fn should_accept_an_inline_timeout_before_registration_returns() {
    let (tracker, transport) =
        DeliveryDriver::connect_with_policy(None, |update| Proposal::Insert {
            deadline: Some(update.now),
            expires: update.now + update.max_age,
        });
    let driver = transport.driver();

    driver.clock.inline.set(true);

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    driver.clock.run_tasks();
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.assert_delays(&[0, 100]);
}

#[test]
fn should_ignore_a_cancelled_timer_with_the_same_deadline() {
    let (tracker, transport) = DeliveryDriver::connect(Some(Duration::from_millis(40)));
    let driver = transport.driver();

    let updates = tracker.sender().unwrap();

    updates
        .submit(&DeliveryDriver::create_status(1, "one"))
        .unwrap();
    assert!(duplex_provider_strategy::Delivery::<Status>::invalidate(&updates, 1).unwrap());
    updates
        .submit(&DeliveryDriver::create_status(2, "two"))
        .unwrap();
    driver.clock.fire_stale_timer();
    driver.clock.assert_delays(&[40, 40]);
    driver.clock.elapse_without_callbacks(10);
    driver.clock.advance(30);
    assert_eq!(driver.messages.borrow().len(), 1);
    driver.clock.assert_delays(&[40, 40, 60]);
}
