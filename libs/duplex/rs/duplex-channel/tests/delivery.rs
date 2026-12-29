use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client_strategy::{Delivery as _, Sender as _};
use duplex_core::{ErrorCode, Role};
use duplex_provider_strategy::{Delivery as _, Sender as _};
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::tracking_client::{Observer, Position};
use duplex_test_support::fixtures::tracking_provider::{self, Status, Tracker};
use duplex_test_support::future::Executor;
use duplex_transport::{DeliveryStatus, Error};

use crate::support::delivery::DeliveryFixture;
use crate::support::lifecycle::CallbackWaker;
use crate::support::relay::WakeRecorder;
use crate::support::teardown::TeardownFixture;

#[test]
fn should_reject_snapshot_bindings_for_older_peers() {
    use duplex_core::Protocol;
    use duplex_test_support::frames::{self, Frame, Slice, Version};
    use tracking_provider::Tracking;

    let (_client, transport, queue) = Memory::create_transports();
    let tracker = duplex_provider::Provider::<Tracker, _>::new(
        &transport,
        ChannelOptions::without_health_checks(),
    )
    .listen()
    .unwrap();

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let open = Slice {
        core: frames::CORE,
        channel: Tracking::CHANNEL_ID,
        sender: Role::Client as u8,
        connection: 0,
        frames: vec![Frame::Open {
            id: 1,
            core: Version { major: 2, minor: 0 },
            protocol: Version { major: 1, minor: 0 },
            fingerprint: Tracking::VERSIONS[0].fingerprint,
            payload: vec![],
        }],
    };

    queue.post(Role::Provider, open.encode());
    queue.deliver();
    assert!(tracker.connection().is_some());

    let updates = tracker.sender().unwrap();

    assert!(matches!(
        updates.bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL),
        Err(Error::Unavailable)
    ));
    assert_eq!(
        duplex_provider_strategy::Delivery::<Status>::invalidate(&updates, 1),
        Err(Error::Unavailable)
    );
    tracker
        .send(&tracking_provider::Notice {
            text: "ready".into(),
        })
        .unwrap();
}

#[test]
fn should_match_delivery_trace() {
    let turns: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("TYPEPORT_TESTS"),
        "/duplex/fixtures/delivery.json"
    )))
    .unwrap();
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);

    observer
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();

    let submit = |pairs: &serde_json::Value| {
        for pair in pairs.as_array().unwrap() {
            let key = serde_json::from_value(pair[0].clone()).unwrap();

            updates
                .submit(&DeliveryFixture::create_position(key, &pair[1].to_string()))
                .unwrap();
        }
    };

    for turn in turns.as_array().unwrap() {
        submit(&turn["submissions"]);
        if let Some(value) = turn.get("prompt") {
            observer
                .send_prompt(&DeliveryFixture::create_event(&value.to_string()))
                .unwrap();
        }

        if turn["flush"] == true {
            updates.flush_delivery().unwrap();
        }

        if let Some(pairs) = turn.get("afterFlush") {
            submit(pairs);
        }

        queue.deliver();

        let expected: Vec<_> = turn["expected"]
            .as_array()
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();

        assert_eq!(received.take(), expected);
    }
}

#[test]
fn should_coalesce_prompt_flushes() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);

    observer
        .send(&DeliveryFixture::create_event("one"))
        .unwrap();
    assert_eq!(queue.take_batches(), Vec::<Vec<u8>>::new());
    observer
        .send_prompt(&DeliveryFixture::create_event("two"))
        .unwrap();
    observer
        .send_prompt(&DeliveryFixture::create_event("three"))
        .unwrap();

    let [batch] = queue.take_batches().try_into().unwrap();

    queue.post(Role::Provider, batch);
    assert_eq!(queue.queued_slices()[0].frames.len(), 2);
    queue.deliver();
    assert_eq!(*received.borrow(), ["one", "two", "three"]);
    queue.stall(Role::Client, 16 << 20);
    assert!(matches!(
        observer.send_prompt(&DeliveryFixture::create_event("four")),
        Err(Error::Rejection(ErrorCode::Overload))
    ));
}

#[test]
fn should_validate_snapshot_proposals() {
    use duplex_strategy_snapshot::Proposal;

    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);

    observer
        .register_strategy(SnapshotStrategy::with_policy(
            DeliveryFixture::LIMITS,
            |update| {
                if update.key == 2 {
                    return Proposal::Refuse;
                }

                if update.previous.is_some() {
                    return Proposal::Replace {
                        handle: duplex_strategy::FrameId::allocate().unwrap(),
                        expires: update.now + update.max_age,
                    };
                }

                update.propose()
            },
        ))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(1, "original"))
        .unwrap();

    let transport = queue.transport(Role::Client);
    let before = transport.delivery_stats::<SnapshotStrategy>().unwrap();

    assert!(matches!(
        updates.submit(&DeliveryFixture::create_position(1, "replacement")),
        Err(Error::Unavailable)
    ));
    assert!(matches!(
        updates.submit(&DeliveryFixture::create_position(2, "refused")),
        Err(Error::Rejection(ErrorCode::Overload))
    ));
    assert_eq!(
        before,
        transport.delivery_stats::<SnapshotStrategy>().unwrap()
    );
    updates.flush_delivery().unwrap();
    queue.deliver();
    assert_eq!(*received.borrow(), ["original"]);
}

#[test]
fn should_schedule_snapshots_during_ordered_writes() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    queue.defer_completion(Role::Client);
    observer
        .send_prompt(&DeliveryFixture::create_event("first"))
        .unwrap();
    observer
        .send(&DeliveryFixture::create_event("prior"))
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(1, "update"))
        .unwrap();
    updates.flush_delivery().unwrap();
    queue.deliver();
    for _ in 0..8 {
        observer
            .send(&DeliveryFixture::create_event("next"))
            .unwrap();
        transport.driver().complete_write();
        queue.deliver();
    }

    let received = received.borrow();

    assert_eq!(received[0..2], ["first", "prior"]);
    assert!(received.iter().any(|text| text == "update"));
}

#[test]
fn should_preserve_snapshot_ordering_boundaries() {
    let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    queue.defer_completion(Role::Client);

    let text = "a".repeat(60_000);

    observer
        .send_prompt(&DeliveryFixture::create_event("first"))
        .unwrap();
    for _ in 0..10 {
        observer
            .send(&DeliveryFixture::create_event(&text))
            .unwrap();
    }

    for key in 0..3 {
        updates
            .submit(&DeliveryFixture::create_position(key, "update"))
            .unwrap();
    }

    updates.flush_delivery().unwrap();
    for _ in 0..16 {
        transport.driver().complete_write();
        queue.run_tasks();
        observer
            .send(&DeliveryFixture::create_event(&text))
            .unwrap();
    }

    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed,
        3
    );
}

#[test]
fn should_schedule_snapshots_between_bundles() {
    for shared in [false, true] {
        DeliveryFixture::check_snapshot_turns(shared);
    }
}

#[test]
fn should_alternate_snapshots_and_ordered_fragments() {
    use duplex_channel::SendOptions;
    use duplex_transport::Bundle;

    let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);
    let options = ChannelOptions::without_health_checks();
    let provider = duplex_provider::Provider::<Tracker, _>::new(&transport, options.clone())
        .listen()
        .unwrap();
    let _reverse =
        duplex_client::Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
            .connect()
            .unwrap();

    queue.deliver();

    let limits = SnapshotLimits {
        keys: 8,
        bytes: 80_000,
        update_bytes: 10_000,
    };

    transport
        .register_strategy(SnapshotStrategy::new(limits))
        .unwrap();

    let updates = provider.sender().unwrap();

    updates
        .bind_delivery::<Status, SnapshotStrategy>(SnapshotOptions {
            limits,
            ..DeliveryFixture::MANUAL
        })
        .unwrap();
    queue.defer_completion(Role::Client);

    let text = "a".repeat(100_000);

    for index in 0..12 {
        observer
            .send_with(
                &DeliveryFixture::create_event(&text),
                SendOptions {
                    bundle: Some(Bundle::Key(index % 3)),
                },
            )
            .unwrap();
    }

    let mut previous = false;

    for _ in 0..32 {
        for entity_id in 0..8 {
            updates
                .submit(&Status {
                    entity_id,
                    text: text[..9_000].into(),
                })
                .unwrap();
        }

        updates.flush_delivery().unwrap();

        let before = transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed;

        transport.driver().complete_write();
        queue.run_tasks();

        let selected = transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed
            > before;

        assert_ne!(selected, previous);
        previous = selected;
    }
}

#[test]
fn should_prioritize_prompt_flush() {
    let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);
    let options = ChannelOptions::without_health_checks();
    let provider = duplex_provider::Provider::<Tracker, _>::new(&transport, options.clone())
        .listen()
        .unwrap();
    let _reverse =
        duplex_client::Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
            .connect()
            .unwrap();

    queue.deliver();

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    queue.defer_completion(Role::Client);
    updates
        .submit(&DeliveryFixture::create_position(1, "update"))
        .unwrap();
    updates.flush_delivery().unwrap();
    provider
        .send_prompt(&Status {
            entity_id: 1,
            text: "next".into(),
        })
        .unwrap();
    assert_eq!(queue.queued_slices().len(), 1);
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed,
        0
    );
    transport.driver().complete_write();
    queue.run_tasks();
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
fn should_reject_invalid_replacements() {
    let (_observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Provider);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    updates
        .submit(&Status {
            entity_id: 1,
            text: "ok".into(),
        })
        .unwrap();

    let before = transport.delivery_stats::<SnapshotStrategy>().unwrap();
    let invalid = Status {
        entity_id: 1,
        text: "".into(),
    };

    assert!(updates.submit(&invalid).is_err());
    assert_eq!(
        transport.delivery_stats::<SnapshotStrategy>().unwrap(),
        before
    );
}

#[test]
fn should_reset_snapshot_bindings_on_reconnect() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Provider);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = tracker.sender().unwrap();

    updates
        .bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();

    let update = Status {
        entity_id: 1,
        text: "next".into(),
    };
    let previous = tracker.connection().unwrap();

    updates.submit(&update).unwrap();
    observer.close(ErrorCode::ClosedChannel);
    queue.deliver();

    let observer = duplex_client::Client::<Observer, _>::new(
        &queue.transport(Role::Client),
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();

    queue.deliver();
    assert_eq!(tracker.connection(), Some(previous));
    assert_eq!(observer.connection(), Some(previous));
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .invalidated,
        1
    );
    assert!(matches!(updates.submit(&update), Err(Error::Unavailable)));

    let updates = tracker.sender().unwrap();

    updates
        .bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    assert_eq!(updates.submit(&update).unwrap(), DeliveryStatus::Stored);
}

#[test]
fn should_release_snapshot_drain() {
    let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(1, "a"))
        .unwrap();
    assert!(Executor::poll(&mut Box::pin(transport.drain())).is_ready());
    queue.stall(Role::Client, 16 << 20);
    updates.flush_delivery().unwrap();
    queue.run_tasks();

    let mut drain = Box::pin(transport.drain());
    let wakes = std::sync::Arc::new(WakeRecorder::default());
    let waker = std::task::Waker::from(wakes.clone());

    assert!(
        drain
            .as_mut()
            .poll(&mut std::task::Context::from_waker(&waker))
            .is_pending()
    );
    assert!(duplex_client_strategy::Delivery::<Position>::invalidate(&updates, 1).unwrap());
    queue.run_tasks();
    assert!(wakes.was_woken());
    assert!(Executor::poll(&mut drain).is_ready());
}

#[test]
fn should_schedule_the_next_snapshot_after_a_drain_waker_panics() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    for id in [1, 2] {
        updates
            .submit(&DeliveryFixture::create_position(id, "a"))
            .unwrap();
    }

    queue.stall(Role::Client, 16 << 20);
    updates.flush_delivery().unwrap();
    queue.run_tasks();

    let waker = CallbackWaker::create(|| panic!("drain waker"));
    let mut drain = std::pin::pin!(transport.drain());

    assert!(
        drain
            .as_mut()
            .poll(&mut std::task::Context::from_waker(&waker))
            .is_pending()
    );
    queue.stall(Role::Client, 0);

    let payload = TeardownFixture::catch(|| {
        duplex_client_strategy::Delivery::<Position>::invalidate(&updates, 1).unwrap();
    });

    TeardownFixture::assert_message(&*payload, "drain waker");
    queue.run_tasks();
    queue.deliver();
    assert_eq!(received.borrow().len(), 1);
}

#[test]
fn should_respect_relay_reservations() {
    let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(1, "a"))
        .unwrap();

    let mut port = None;
    let mut relay = duplex_relay::Relay::spawn_channel(
        &transport,
        crate::support::CHANNEL,
        Role::Provider,
        |p| {
            port = Some(p);
        },
    );
    let (mut sender, _receiver) = port.unwrap().split();
    let data = duplex_test_support::frames::Frame::ResponseEnd {
        id: 0,
        body: vec![6; 2000],
    };
    let bytes = crate::support::CalculatorFixture::create_batch(
        Role::Provider,
        crate::support::CONNECTION,
        vec![data],
    )
    .encode();

    queue.stall(Role::Client, (16 << 20) - 1024);
    assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());
    assert!(Executor::poll(&mut relay).is_pending());
    assert_eq!(
        updates
            .submit(&DeliveryFixture::create_position(1, "b"))
            .unwrap(),
        DeliveryStatus::Replaced
    );
    assert!(matches!(
        updates.submit(&DeliveryFixture::create_position(2, "c")),
        Err(Error::Rejection(ErrorCode::Overload))
    ));
    queue.resume(Role::Client);
    transport.downgrade().resume_writes();
    assert_eq!(queue.queued_slices().len(), 1);
}

#[test]
fn should_preserve_committed_snapshot_fragments() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let transport = queue.transport(Role::Client);
    let limits = SnapshotLimits {
        keys: 4,
        bytes: 512_000,
        update_bytes: 256_000,
    };

    transport
        .register_strategy(SnapshotStrategy::new(limits))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(SnapshotOptions {
            limits,
            ..DeliveryFixture::MANUAL
        })
        .unwrap();

    let first = "a".repeat(200_000);

    queue.defer_completion(Role::Client);
    updates
        .submit(&DeliveryFixture::create_position(1, &first))
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(2, "b"))
        .unwrap();
    updates.flush_delivery().unwrap();
    queue.run_tasks();
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .committed,
        1
    );
    assert_eq!(
        updates
            .submit(&DeliveryFixture::create_position(1, "later"))
            .unwrap(),
        DeliveryStatus::Stored
    );
    updates.flush_delivery().unwrap();
    observer
        .send_prompt(&DeliveryFixture::create_event("event"))
        .unwrap();
    for _ in 0..8 {
        transport.driver().complete_write();
        queue.deliver();
        if received.borrow().len() == 4 {
            break;
        }
    }

    assert_eq!(
        *received.borrow(),
        [first, "event".into(), "b".into(), "later".into()]
    );
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_bytes,
        0
    );
}

#[test]
fn should_replace_pending_snapshots() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let transport = queue.transport(Role::Client);

    let updates = observer.sender().unwrap();

    assert!(
        updates
            .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .is_err()
    );
    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();
    assert!(
        transport
            .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
            .is_err()
    );
    updates
        .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    assert_eq!(
        updates
            .submit(&DeliveryFixture::create_position(1, "a"))
            .unwrap(),
        DeliveryStatus::Stored
    );
    updates
        .submit(&DeliveryFixture::create_position(2, "b"))
        .unwrap();
    updates.flush_delivery().unwrap();
    queue.stall(Role::Client, 16 << 20);
    queue.deliver();
    assert!(received.borrow().is_empty());
    assert_eq!(
        updates
            .submit(&DeliveryFixture::create_position(1, "c"))
            .unwrap(),
        DeliveryStatus::Replaced
    );
    queue.resume(Role::Client);
    assert!(
        updates
            .submit(&DeliveryFixture::create_position(1, &"x".repeat(90)))
            .is_err()
    );
    updates
        .submit(&DeliveryFixture::create_position(3, "d"))
        .unwrap();
    assert!(
        updates
            .submit(&DeliveryFixture::create_position(4, "e"))
            .is_err()
    );
    transport.downgrade().resume_writes();
    queue.deliver();
    assert_eq!(*received.borrow(), ["c", "b"]);
    assert!(duplex_client_strategy::Delivery::<Position>::invalidate(&updates, 3).unwrap());

    let stats = transport
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap();

    assert_eq!(
        (
            stats.pending_keys,
            stats.pending_bytes,
            stats.committed,
            stats.replaced,
            stats.invalidated
        ),
        (0, 0, 2, 1, 1)
    );
}

#[test]
fn should_expire_blocked_snapshots() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let transport = queue.transport(Role::Client);

    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let updates = observer.sender().unwrap();

    updates
        .bind_delivery::<Position, SnapshotStrategy>(SnapshotOptions {
            interval: Some(Duration::from_millis(40)),
            ..DeliveryFixture::MANUAL
        })
        .unwrap();
    updates
        .submit(&DeliveryFixture::create_position(1, "one"))
        .unwrap();
    queue.advance(Duration::from_millis(30));
    updates
        .submit(&DeliveryFixture::create_position(1, "two"))
        .unwrap();
    queue.advance(Duration::from_millis(10));
    queue.deliver();
    assert_eq!(*received.borrow(), ["two"]);
    updates
        .submit(&DeliveryFixture::create_position(1, "three"))
        .unwrap();

    let charge = transport
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap()
        .pending_bytes;

    queue.stall(Role::Client, 16 << 20);
    queue.advance(DeliveryFixture::MANUAL.max_age);
    queue.deliver();
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .expired,
        1
    );
    queue.stall(Role::Client, (16 << 20) - charge);
    assert_eq!(
        updates
            .submit(&DeliveryFixture::create_position(1, "three"))
            .unwrap(),
        DeliveryStatus::Stored
    );
    assert!(duplex_client_strategy::Delivery::<Position>::invalidate(&updates, 1).unwrap());
    queue.resume(Role::Client);
    updates
        .submit(&DeliveryFixture::create_position(1, "four"))
        .unwrap();
    observer.close(ErrorCode::ClosedChannel);
    queue.deliver();
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_bytes,
        0
    );
    assert_eq!(*received.borrow(), ["two"]);
}

#[test]
fn should_admit_a_relay_batch_once() {
    use duplex_core::Protocol;
    use duplex_test_support::fixtures::calculator_provider::Calculation;
    use duplex_test_support::frames::{CORE, Frame, Key, Slice};

    const LIMIT: usize = 16 << 20;
    const CHANNEL: u32 = Calculation::CHANNEL_ID;

    for (room, driver_bytes) in [(128, 0), (26, 1), (2, 1), (1, 0)] {
        let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
        let transport = queue.transport(Role::Client);
        let limits = SnapshotLimits {
            keys: 5,
            update_bytes: 4 << 20,
            bytes: LIMIT - 1,
        };

        transport
            .register_strategy(SnapshotStrategy::new(limits))
            .unwrap();

        let updates = observer.sender().unwrap();

        updates
            .bind_delivery::<Position, SnapshotStrategy>(SnapshotOptions {
                limits,
                interval: None,
                max_age: Duration::from_secs(60),
            })
            .unwrap();

        let chunk = "x".repeat(3_350_000);

        for entity_id in 1..=4 {
            updates
                .submit(&DeliveryFixture::create_position(entity_id, &chunk))
                .unwrap();
        }

        let used = transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_bytes;
        let overhead = used / 4 - chunk.len();

        updates
            .submit(&DeliveryFixture::create_position(
                5,
                &"y".repeat(LIMIT - room - used - overhead),
            ))
            .unwrap();
        assert_eq!(
            transport
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .pending_bytes,
            LIMIT - room
        );

        let mut port = None;
        let mut relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |task_port| {
                port = Some(task_port);
            });
        let (mut sender, _receiver) = port.unwrap().split();
        let slices = [Frame::Ping, Frame::Pong].map(|frame| {
            (
                Key::Route,
                Slice {
                    channel: CHANNEL,
                    sender: Role::Provider as u8,
                    connection: 1,
                    core: CORE,
                    frames: vec![frame],
                },
            )
        });
        let bytes = Slice::encode_slices(CORE, &slices);

        assert_eq!(bytes.len(), 25);

        if driver_bytes != 0 {
            queue.stall(Role::Client, driver_bytes);
        }

        assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());

        let _ = Executor::poll(&mut relay);

        queue.run_tasks();

        let _ = Executor::poll(&mut relay);

        let initial_slices = queue.queued_slices().len();

        if driver_bytes != 0 {
            queue.resume(Role::Client);
            transport.downgrade().resume_writes();

            let _ = Executor::poll(&mut relay);

            queue.run_tasks();

            let _ = Executor::poll(&mut relay);
        }

        let frames: Vec<_> = queue
            .queued_slices()
            .into_iter()
            .flat_map(|slice| slice.frames)
            .collect();
        let receipt = Executor::poll(&mut Box::pin(sender.flush()));

        assert_eq!(
            initial_slices == 0,
            room == 2,
            "room={room}, driver={driver_bytes}, initial={initial_slices}"
        );
        assert_eq!(
            frames,
            [Frame::Ping, Frame::Pong],
            "room={room}, driver={driver_bytes}"
        );
        assert!(
            matches!(receipt, std::task::Poll::Ready(Ok(()))),
            "room={room}, driver={driver_bytes}, receipt={receipt:?}"
        );
        assert_eq!(
            transport
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .pending_bytes,
            LIMIT - room
        );
    }
}

#[test]
fn should_forward_all_slices_after_capacity_returns() {
    use duplex_core::Protocol;
    use duplex_test_support::fixtures::calculator_provider::Calculation;
    use duplex_test_support::frames::{CORE, Frame, Key, Slice};

    const LIMIT: usize = 16 << 20;
    const CHANNEL: u32 = Calculation::CHANNEL_ID;

    // 1. B > T with multiple slices, pending manual snapshot, and empty output; refresh manual value
    //    without flushing; verify one receipt after the last completion and sibling sends next.
    {
        let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
        let received = DeliveryFixture::record_updates(&tracker);
        let transport = queue.transport(Role::Client);
        let limits = SnapshotLimits {
            keys: 2,
            update_bytes: 1024,
            bytes: 2048,
        };

        transport
            .register_strategy(SnapshotStrategy::new(limits))
            .unwrap();

        let updates = observer.sender().unwrap();

        updates
            .bind_delivery::<Position, SnapshotStrategy>(SnapshotOptions {
                limits,
                interval: None,
                max_age: Duration::from_secs(60),
            })
            .unwrap();
        updates
            .submit(&DeliveryFixture::create_position(1, "manual-v1"))
            .unwrap();

        let mut port = None;
        let mut relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |task_port| {
                port = Some(task_port);
            });
        let (mut sender, _receiver) = port.unwrap().split();

        let big_body = vec![b'z'; (LIMIT / 2) + 1024];
        let slices = [
            (
                Key::Route,
                Slice {
                    channel: CHANNEL,
                    sender: Role::Provider as u8,
                    connection: 1,
                    core: CORE,
                    frames: vec![Frame::ResponseEnd {
                        id: 1,
                        body: big_body.clone(),
                    }],
                },
            ),
            (
                Key::Route,
                Slice {
                    channel: CHANNEL,
                    sender: Role::Provider as u8,
                    connection: 1,
                    core: CORE,
                    frames: vec![Frame::ResponseEnd {
                        id: 2,
                        body: big_body,
                    }],
                },
            ),
        ];
        let bytes = Slice::encode_slices(CORE, &slices);

        assert!(bytes.len() > LIMIT);

        queue.defer_completion(Role::Client);
        assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());

        let _ = Executor::poll(&mut relay);

        queue.run_tasks();

        // While the oversized relay batch drains in chunks, receipt must stay pending and manual value can refresh.
        assert!(Executor::poll(&mut Box::pin(sender.flush())).is_pending());
        assert_eq!(
            updates
                .submit(&DeliveryFixture::create_position(1, "manual-v2"))
                .unwrap(),
            DeliveryStatus::Replaced
        );

        let mut completions = 0usize;

        while Executor::poll(&mut Box::pin(sender.flush())).is_pending() {
            transport.driver().complete_write();
            queue.run_tasks();

            let _ = Executor::poll(&mut relay);

            completions += 1;
            assert!(completions < 1000, "relay drain did not finish");
        }

        assert!(completions > 1);
        assert_eq!(
            transport
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .committed,
            0
        );

        // Sibling channel can send immediately after the relay completes.
        observer
            .send(&DeliveryFixture::create_event("sibling"))
            .unwrap();
        queue.run_tasks();
        transport.driver().complete_write();
        queue.deliver();
        assert_eq!(*received.borrow(), ["sibling"]);
    }

    // 2. Changes to driver queue depth while waiting, and detach while waiting releases reservation.
    {
        let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
        let received = DeliveryFixture::record_updates(&tracker);
        let transport = queue.transport(Role::Client);
        let limits = SnapshotLimits {
            keys: 5,
            update_bytes: 4 << 20,
            bytes: LIMIT - 1,
        };

        transport
            .register_strategy(SnapshotStrategy::new(limits))
            .unwrap();

        let updates = observer.sender().unwrap();

        updates
            .bind_delivery::<Position, SnapshotStrategy>(SnapshotOptions {
                limits,
                interval: None,
                max_age: Duration::from_secs(60),
            })
            .unwrap();

        let chunk = "x".repeat(3_350_000);

        for entity_id in 1..=4 {
            updates
                .submit(&DeliveryFixture::create_position(entity_id, &chunk))
                .unwrap();
        }

        let used = transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_bytes;
        let overhead = used / 4 - chunk.len();

        updates
            .submit(&DeliveryFixture::create_position(
                5,
                &"y".repeat(LIMIT - 2 - used - overhead),
            ))
            .unwrap();

        let mut port = None;
        let mut relay =
            duplex_relay::Relay::spawn_channel(&transport, CHANNEL, Role::Provider, |task_port| {
                port = Some(task_port);
            });
        let (mut sender, _receiver) = port.unwrap().split();
        let slices = [Frame::Ping, Frame::Pong].map(|frame| {
            (
                Key::Route,
                Slice {
                    channel: CHANNEL,
                    sender: Role::Provider as u8,
                    connection: 1,
                    core: CORE,
                    frames: vec![frame],
                },
            )
        });
        let bytes = Slice::encode_slices(CORE, &slices);

        queue.stall(Role::Client, 1);
        assert!(Executor::poll(&mut Box::pin(sender.send(&bytes))).is_ready());

        let _ = Executor::poll(&mut relay);

        queue.run_tasks();
        assert_eq!(queue.queued_slices(), []);

        transport.downgrade().resume_writes();
        observer
            .send(&DeliveryFixture::create_event("sibling"))
            .unwrap();
        queue.deliver();
        assert_eq!(*received.borrow(), ["sibling"]);
        assert!(Executor::poll(&mut Box::pin(sender.flush())).is_pending());

        queue.stall(Role::Client, 64);
        transport.downgrade().resume_writes();
        queue.run_tasks();
        assert_eq!(queue.queued_slices(), []);

        drop(relay);
        queue.stall(Role::Client, 1);
        transport.downgrade().resume_writes();
        queue.run_tasks();

        observer
            .send(&DeliveryFixture::create_event("after-detach"))
            .unwrap();
        queue.resume(Role::Client);
        queue.deliver();
        assert_eq!(*received.borrow(), ["sibling", "after-detach"]);
    }
}
