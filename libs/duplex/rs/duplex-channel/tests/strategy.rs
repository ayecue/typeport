use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client_strategy::{Delivery as _, Sender as _};
use duplex_core::{ErrorCode, Role};
use duplex_provider_strategy::{Delivery as _, Sender as _};
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Log};
use duplex_test_support::fixtures::tracking_client::{self as client, Observer, Position};
use duplex_test_support::fixtures::tracking_provider::{
    self, Location, Point, Position as ProviderPosition, Status, Tracker,
};
use duplex_test_support::{Memory, Recorder};
use duplex_transport::Error;

use crate::support::delivery::DeliveryFixture;
use crate::support::strategy::{FirstValue, ForeignReplacement, ReentrantStrategy};

#[test]
fn should_await_a_change_after_empty_selection() {
    let (_observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Provider);

    transport
        .register_strategy(FirstValue::until_flush())
        .unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, FirstValue>(80)
        .unwrap();
    provider_sender
        .submit(&Location {
            at: Point { x: 0, y: 0 },
            entity_id: 1,
        })
        .unwrap();
    assert!((0..8).any(|_| !queue.run_task()));
    assert_eq!(queue.queued_batches(), Vec::<Vec<u8>>::new());
    provider_sender.flush_delivery().unwrap();
    queue.run_tasks();
    assert_eq!(
        transport.delivery_stats::<FirstValue>().unwrap(),
        Some((1, None))
    );
}

#[test]
fn should_rotate_registered_strategies() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let (received, record) = Recorder::create();
    let status = record.clone();

    observer.subscribe::<client::Status>(move |message, _| status(message.entity_id));
    observer.subscribe::<client::Location>(move |message, _| record(message.entity_id));

    let transport = queue.transport(Role::Provider);

    transport.register_strategy(FirstValue::default()).unwrap();
    transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, FirstValue>(80)
        .unwrap();
    provider_sender
        .bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    assert!(
        provider_sender
            .bind_delivery::<Location, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .is_err()
    );

    let location = Location {
        at: Point { x: 0, y: 0 },
        entity_id: 1,
    };

    provider_sender.submit(&location).unwrap();
    assert!(matches!(
        provider_sender.submit(&location),
        Err(Error::Rejection(ErrorCode::Overload))
    ));
    provider_sender
        .submit(&Status {
            text: "first".into(),
            entity_id: 2,
        })
        .unwrap();
    provider_sender
        .submit(&Status {
            text: "second".into(),
            entity_id: 2,
        })
        .unwrap();
    provider_sender.flush_delivery().unwrap();
    queue.deliver();
    assert_eq!(*received.borrow(), [1, 2]);
    assert_eq!(
        transport.delivery_stats::<FirstValue>().unwrap(),
        Some((1, None))
    );
    assert_eq!(
        transport
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .replaced,
        1
    );
}

#[test]
fn should_limit_delivery_turns() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let (received, record) = Recorder::create();
    let status = record.clone();

    observer.subscribe::<client::Status>(move |message, _| status(message.entity_id));
    observer.subscribe::<client::Location>(move |_, _| record(u32::MAX));

    let transport = queue.transport(Role::Provider);
    let limits = SnapshotLimits {
        keys: 1025,
        bytes: 65536,
        update_bytes: 80,
    };

    transport
        .register_strategy(SnapshotStrategy::new(limits))
        .unwrap();
    transport.register_strategy(FirstValue::default()).unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Status, SnapshotStrategy>(SnapshotOptions {
            limits,
            ..DeliveryFixture::MANUAL
        })
        .unwrap();
    provider_sender
        .bind_delivery::<Location, FirstValue>(80)
        .unwrap();
    for entity_id in 0..1025 {
        provider_sender
            .submit(&Status {
                text: "a".into(),
                entity_id,
            })
            .unwrap();
    }

    provider_sender
        .submit(&Location {
            at: Point { x: 0, y: 0 },
            entity_id: 1,
        })
        .unwrap();
    provider_sender.flush_delivery().unwrap();
    queue.deliver();
    assert_eq!(received.borrow()[1023..], [1023, u32::MAX, 1024]);
}

#[test]
fn should_scope_handles_to_the_transport() {
    let first = Memory::create_connected_pair::<Observer, Tracker>();
    let second = Memory::create_connected_pair::<Observer, Tracker>();
    let acquire = |tracker: &duplex_provider::ProviderChannel<Tracker, Memory>,
                   queue: &duplex_test_support::MemoryQueue| {
        let transport = queue.transport(Role::Provider);

        transport.register_strategy(FirstValue::default()).unwrap();

        let provider_sender = tracker.sender().unwrap();

        provider_sender
            .bind_delivery::<Location, FirstValue>(80)
            .unwrap();
        provider_sender
            .submit(&Location {
                at: Point { x: 0, y: 0 },
                entity_id: 1,
            })
            .unwrap();

        transport
            .delivery_stats::<FirstValue>()
            .unwrap()
            .unwrap()
            .1
            .unwrap()
    };

    assert_ne!(acquire(&first.1, &first.2), acquire(&second.1, &second.2));
}

#[test]
fn should_reject_foreign_handles() {
    let (_observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Provider);

    transport.register_strategy(FirstValue::default()).unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, FirstValue>(80)
        .unwrap();
    provider_sender
        .submit(&Location {
            at: Point { x: 0, y: 0 },
            entity_id: 1,
        })
        .unwrap();

    let (_, Some(id)) = transport.delivery_stats::<FirstValue>().unwrap().unwrap() else {
        panic!("missing pending frame")
    };

    transport.register_strategy(ForeignReplacement(id)).unwrap();
    provider_sender
        .bind_delivery::<Status, ForeignReplacement>(())
        .unwrap();

    let status = Status {
        text: "foreign".into(),
        entity_id: 1,
    };

    assert!(matches!(
        provider_sender.submit(&status),
        Err(Error::Unavailable)
    ));
    assert!(
        !duplex_provider_strategy::Delivery::<Status>::invalidate(&provider_sender, 1).unwrap()
    );
    queue.deliver();
    assert_eq!(
        transport.delivery_stats::<FirstValue>().unwrap(),
        Some((1, None))
    );
}

#[test]
fn should_allow_disconnect_inside_strategy_release() {
    let (near, far, queue) = Memory::create_transports();
    let tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
            .listen()
            .unwrap();
    let observer = duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let peer_observer =
        duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
            .connect()
            .unwrap();
    let peer_tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
            .listen()
            .unwrap();
    let (positions, record_position) = Recorder::create();

    peer_tracker
        .subscribe::<ProviderPosition>(move |position, _| record_position(position.entity_id));
    queue.deliver();

    let released = Rc::new(RefCell::new(Vec::new()));
    let reentrant_bind = Rc::new(RefCell::new(None));

    near.register_strategy(ReentrantStrategy::new(Rc::clone(&released)).with_release({
        let near = near.clone();
        let observer = observer.clone();
        let reentrant_bind = Rc::clone(&reentrant_bind);

        move || {
            assert!(matches!(
                near.delivery_stats::<ReentrantStrategy>(),
                Err(duplex_transport::Busy)
            ));

            let bind_err = observer
                .sender()
                .unwrap()
                .bind_delivery::<client::Position, ReentrantStrategy>(())
                .err();

            reentrant_bind.replace(bind_err);
            near.downgrade().handle_disconnect();
        }
    }))
    .unwrap();
    near.register_strategy(FirstValue::until_flush()).unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, ReentrantStrategy>(())
        .unwrap();

    let client_sender = observer.sender().unwrap();

    client_sender
        .bind_delivery::<client::Position, FirstValue>(128)
        .unwrap();
    client_sender
        .submit(&client::Position {
            entity_id: 9,
            text: "stale".into(),
        })
        .unwrap();

    tracker.close(ErrorCode::ClosedChannel);
    queue.deliver();

    assert_eq!(*reentrant_bind.borrow(), Some(Error::Unavailable));
    assert_eq!(released.borrow().len(), 1);
    assert_eq!(near.delivery_stats::<ReentrantStrategy>().unwrap(), None);
    assert_eq!(near.delivery_stats::<FirstValue>().unwrap(), None);
    assert!(positions.borrow().is_empty());
    drop(peer_observer);
}

#[test]
fn should_close_sibling_and_send_ordinary_during_strategy_release() {
    let (near, far, queue) = Memory::create_transports();
    let tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
            .listen()
            .unwrap();
    let observer = duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let calculator =
        duplex_provider::Provider::<Calculator, Memory>::new(&near, ChannelOptions::default())
            .listen()
            .unwrap();
    let peer_observer =
        duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
            .connect()
            .unwrap();
    let peer_tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
            .listen()
            .unwrap();
    let peer_user = duplex_client::Client::<User, Memory>::new(&far, ChannelOptions::default())
        .connect()
        .unwrap();

    let (positions, record_position) = Recorder::create();
    let (logs, record_log) = Recorder::create();

    peer_tracker
        .subscribe::<ProviderPosition>(move |position, _| record_position(position.entity_id));
    peer_user.subscribe::<duplex_test_support::fixtures::calculator_client::Progress>(|_, _| {});
    calculator.subscribe::<Log>(move |log, _| record_log(log.text.to_owned()));
    queue.deliver();

    let (received_notices, record_notice) = Recorder::create();

    peer_observer.subscribe::<client::Notice>(move |notice, _| {
        record_notice(notice.text.to_owned());
    });

    let (received_confirms, record_confirm) = Recorder::create();

    peer_user.handle(
        move |confirm: duplex_test_support::fixtures::calculator_client::Confirm,
              responder,
              _next| {
            record_confirm(confirm.question.len());
            responder.respond(true);
        },
    );

    let released = Rc::new(RefCell::new(Vec::new()));
    let reentrant_submission = Rc::new(RefCell::new(None));
    let sync_reply = Rc::new(RefCell::new(None));

    near.register_strategy(ReentrantStrategy::new(Rc::clone(&released)).with_release({
        let observer = observer.clone();
        let calculator = calculator.clone();
        let reentrant_submission = Rc::clone(&reentrant_submission);
        let sync_reply = Rc::clone(&sync_reply);

        move || {
            let err = observer
                .sender()
                .unwrap()
                .submit(&client::Position {
                    entity_id: 1,
                    text: "blocked".into(),
                })
                .err();

            reentrant_submission.replace(err);
            // Close a second bound channel inside release (must not panic or drop its release).
            observer.close(ErrorCode::ClosedChannel);

            // Synchronous ordinary send exceeding one batch forces flush_output -> is_registered /
            // select / snapshot while strategy release is still active.
            let pending = calculator
                .send(
                    &duplex_test_support::fixtures::calculator_provider::Confirm {
                        question: "q".repeat(66_000).into(),
                    },
                )
                .expect("ordinary send during strategy release succeeds");

            sync_reply.replace(Some(pending));
        }
    }))
    .unwrap();
    near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, ReentrantStrategy>(())
        .unwrap();

    let client_sender = observer.sender().unwrap();

    client_sender
        .bind_delivery::<client::Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    client_sender
        .submit(&client::Position {
            entity_id: 7,
            text: "stale-sibling".into(),
        })
        .unwrap();
    assert_eq!(
        near.delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_keys,
        1
    );

    tracker.close(ErrorCode::ClosedChannel);
    queue.deliver();

    assert_eq!(*reentrant_submission.borrow(), Some(Error::Unavailable));
    assert_eq!(released.borrow().len(), 1);

    let snapshot_stats = near
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .expect("SnapshotStrategy registration survives");

    assert_eq!(snapshot_stats.pending_keys, 0);
    assert_eq!(snapshot_stats.pending_bytes, 0);
    assert!(
        positions.borrow().is_empty(),
        "closed sibling snapshot must not be delivered"
    );
    assert_eq!(*received_confirms.borrow(), [66_000]);
    assert_eq!(
        duplex_test_support::future::Executor::poll_ready_output(
            sync_reply.borrow_mut().take().unwrap()
        ),
        Ok(true)
    );
    assert!(logs.borrow().is_empty());
    assert!(received_notices.borrow().is_empty());
}

#[test]
fn should_preserve_surviving_sibling_capacity_after_release() {
    let (near, far, queue) = Memory::create_transports();
    let tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
            .listen()
            .unwrap();
    let observer = duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
        .connect()
        .unwrap();
    let peer_observer =
        duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
            .connect()
            .unwrap();
    let peer_tracker =
        duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
            .listen()
            .unwrap();

    let (positions, record_position) = Recorder::create();

    peer_tracker
        .subscribe::<ProviderPosition>(move |position, _| record_position(position.entity_id));
    queue.deliver();

    let released = Rc::new(RefCell::new(Vec::new()));

    near.register_strategy(ReentrantStrategy::new(Rc::clone(&released)).with_release({
        let tracker = tracker.clone();

        move || {
            // Nested close on already-closing route must be a harmless no-op.
            tracker.close(ErrorCode::ClosedChannel);
        }
    }))
    .unwrap();
    near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let provider_sender = tracker.sender().unwrap();

    provider_sender
        .bind_delivery::<Location, ReentrantStrategy>(())
        .unwrap();

    let client_sender = observer.sender().unwrap();

    client_sender
        .bind_delivery::<client::Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();
    client_sender
        .submit(&client::Position {
            entity_id: 55,
            text: "survives".into(),
        })
        .unwrap();

    tracker.close(ErrorCode::ClosedChannel);
    queue.deliver();

    assert_eq!(released.borrow().len(), 1);
    assert_eq!(
        near.delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_keys,
        1
    );
    assert!(positions.borrow().is_empty());

    client_sender.flush_delivery().unwrap();
    queue.deliver();
    assert_eq!(*positions.borrow(), [55]);
    assert_eq!(
        near.delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_keys,
        0
    );
    drop(peer_observer);
}

#[test]
fn should_restore_write_capacity_after_a_strategy_callback_closes_another_channel() {
    for callback in ["validate", "bind", "stats", "invalidate"] {
        let (observer, _peer, queue) = Memory::create_connected_pair::<Observer, Tracker>();
        let near = queue.transport(Role::Client);
        let options = ChannelOptions::without_health_checks();
        let tracker = duplex_provider::Provider::<Tracker, _>::new(&near, options.clone())
            .listen()
            .unwrap();
        let _reverse =
            duplex_client::Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
                .connect()
                .unwrap();

        queue.deliver();
        near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
            .unwrap();

        let client_sender = observer.sender().unwrap();

        client_sender
            .bind_delivery::<Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .unwrap();
        client_sender
            .submit(&DeliveryFixture::create_position(1, &"x".repeat(60)))
            .unwrap();

        let charge = near
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap()
            .pending_bytes;
        let close = {
            let observer = observer.clone();

            move || observer.close(ErrorCode::ClosedChannel)
        };
        let strategy = ReentrantStrategy::default();

        near.register_strategy(match callback {
            "validate" => strategy.with_validate(close),
            "bind" => strategy.with_bind(close),
            "stats" => strategy.with_stats(close),
            "invalidate" => strategy.with_invalidate(close),
            _ => unreachable!(),
        })
        .unwrap();

        let provider_sender = tracker.sender().unwrap();

        if callback != "validate" {
            provider_sender
                .bind_delivery::<Location, ReentrantStrategy>(())
                .unwrap();
        }

        if callback == "stats" {
            assert_eq!(
                near.delivery_stats::<ReentrantStrategy>().unwrap(),
                Some(None)
            );
        } else if callback == "invalidate" {
            assert!(
                !duplex_provider_strategy::Delivery::<Location>::invalidate(&provider_sender, 7)
                    .unwrap()
            );
        }

        // Check the writer before a flush or stats call can refresh its byte count.
        queue.stall(Role::Client, (16 << 20) - charge);

        let result = tracker.send(&tracking_provider::Notice { text: "ok".into() });

        assert_eq!(result, Ok(()), "{callback}");
        queue.resume(Role::Client);
        queue.deliver();
    }
}

#[test]
fn should_abort_bind_when_callback_closes_route_or_disconnects() {
    for mode in ["close-self", "disconnect", "close-sibling"] {
        let (near, far, queue) = Memory::create_transports();
        let tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
                .listen()
                .unwrap();
        let observer =
            duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_observer =
            duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
                .listen()
                .unwrap();

        let (positions, record_position) = Recorder::create();
        let (locations, record_location) = Recorder::create();

        peer_tracker
            .subscribe::<ProviderPosition>(move |position, _| record_position(position.entity_id));
        peer_observer.subscribe::<client::Location>(move |loc, _| record_location(loc.entity_id));
        queue.deliver();

        let released = Rc::new(RefCell::new(Vec::new()));

        near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
            .unwrap();

        let client_sender = observer.sender().unwrap();

        client_sender
            .bind_delivery::<client::Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .unwrap();
        client_sender
            .submit(&client::Position {
                entity_id: 12,
                text: "sibling".into(),
            })
            .unwrap();

        near.register_strategy(ReentrantStrategy::new(Rc::clone(&released)).with_bind({
            let near = near.clone();
            let tracker = tracker.clone();
            let observer = observer.clone();

            move || match mode {
                "close-self" => tracker.close(ErrorCode::ClosedChannel),
                "disconnect" => near.downgrade().handle_disconnect(),
                "close-sibling" => observer.close(ErrorCode::ClosedChannel),
                _ => unreachable!(),
            }
        }))
        .unwrap();

        let provider_sender = tracker.sender().unwrap();
        let result = provider_sender.bind_delivery::<Location, ReentrantStrategy>(());

        queue.deliver();

        match mode {
            "close-self" => {
                assert_eq!(result, Err(Error::Unavailable));
                assert_eq!(released.borrow().len(), 1);
                assert!(matches!(
                    provider_sender.submit(&Location {
                        at: Point { x: 1, y: 2 },
                        entity_id: 1,
                    }),
                    Err(Error::ChannelEnd(_))
                ));
                client_sender.flush_delivery().unwrap();
                queue.deliver();
                assert_eq!(*positions.borrow(), [12]);
            }
            "disconnect" => {
                assert_eq!(result, Err(Error::Unavailable));
                assert_eq!(released.borrow().len(), 1);
                assert_eq!(near.delivery_stats::<ReentrantStrategy>().unwrap(), None);
                assert_eq!(near.delivery_stats::<SnapshotStrategy>().unwrap(), None);
                assert!(positions.borrow().is_empty());
            }
            "close-sibling" => {
                assert_eq!(result, Ok(()));
                assert_eq!(
                    near.delivery_stats::<SnapshotStrategy>()
                        .unwrap()
                        .unwrap()
                        .pending_keys,
                    0
                );
                assert!(positions.borrow().is_empty());
                provider_sender
                    .submit(&Location {
                        at: Point { x: 3, y: 4 },
                        entity_id: 88,
                    })
                    .unwrap();
                queue.deliver();
                assert_eq!(*locations.borrow(), [88]);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn should_reject_a_submission_when_callback_closes_route_or_disconnects() {
    for disconnect in [false, true] {
        let (near, far, queue) = Memory::create_transports();
        let tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
                .listen()
                .unwrap();
        let observer =
            duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_observer =
            duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
                .listen()
                .unwrap();

        let (locations, record_location) = Recorder::create();
        let (positions, record_position) = Recorder::create();

        peer_observer.subscribe::<client::Location>(move |loc, _| record_location(loc.entity_id));
        peer_tracker.subscribe::<ProviderPosition>(move |pos, _| record_position(pos.entity_id));
        queue.deliver();

        let released = Rc::new(RefCell::new(Vec::new()));

        near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
            .unwrap();

        let client_sender = observer.sender().unwrap();

        client_sender
            .bind_delivery::<client::Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .unwrap();
        client_sender
            .submit(&client::Position {
                entity_id: 33,
                text: "keep".into(),
            })
            .unwrap();

        near.register_strategy(ReentrantStrategy::new(Rc::clone(&released)).with_submit({
            let near = near.clone();
            let tracker = tracker.clone();

            move || {
                if disconnect {
                    near.downgrade().handle_disconnect();
                } else {
                    tracker.close(ErrorCode::ClosedChannel);
                }
            }
        }))
        .unwrap();

        let provider_sender = tracker.sender().unwrap();

        provider_sender
            .bind_delivery::<Location, ReentrantStrategy>(())
            .unwrap();

        let result = provider_sender.submit(&Location {
            at: Point { x: 1, y: 1 },
            entity_id: 4,
        });

        queue.deliver();

        assert_eq!(result, Err(Error::Unavailable), "disconnect={disconnect}");
        assert_eq!(released.borrow().len(), 1, "disconnect={disconnect}");
        assert!(
            locations.borrow().is_empty(),
            "stale submitted frame must not be delivered"
        );

        if disconnect {
            assert_eq!(near.delivery_stats::<SnapshotStrategy>().unwrap(), None);
            assert!(positions.borrow().is_empty());
        } else {
            client_sender.flush_delivery().unwrap();
            queue.deliver();
            assert_eq!(*positions.borrow(), [33]);
        }
    }
}

#[test]
fn should_discard_selection_when_select_closes_route_or_disconnects() {
    for mode in ["close-self", "disconnect", "close-sibling"] {
        let (near, far, queue) = Memory::create_transports();
        let tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&near, ChannelOptions::default())
                .listen()
                .unwrap();
        let observer =
            duplex_client::Client::<Observer, Memory>::new(&near, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_observer =
            duplex_client::Client::<Observer, Memory>::new(&far, ChannelOptions::default())
                .connect()
                .unwrap();
        let peer_tracker =
            duplex_provider::Provider::<Tracker, Memory>::new(&far, ChannelOptions::default())
                .listen()
                .unwrap();

        let (locations, record_location) = Recorder::create();
        let (positions, record_position) = Recorder::create();

        peer_observer.subscribe::<client::Location>(move |loc, _| record_location(loc.entity_id));
        peer_tracker.subscribe::<ProviderPosition>(move |pos, _| record_position(pos.entity_id));
        queue.deliver();

        let released = Rc::new(RefCell::new(Vec::new()));
        let accept = mode != "close-sibling";

        near.register_strategy(
            ReentrantStrategy::new(Rc::clone(&released)).with_select(accept, {
                let near = near.clone();
                let tracker = tracker.clone();
                let observer = observer.clone();

                move || match mode {
                    "close-self" => tracker.close(ErrorCode::ClosedChannel),
                    "disconnect" => near.downgrade().handle_disconnect(),
                    "close-sibling" => observer.close(ErrorCode::ClosedChannel),
                    _ => unreachable!(),
                }
            }),
        )
        .unwrap();
        near.register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
            .unwrap();

        let provider_sender = tracker.sender().unwrap();

        provider_sender
            .bind_delivery::<Location, ReentrantStrategy>(())
            .unwrap();

        let client_sender = observer.sender().unwrap();

        client_sender
            .bind_delivery::<client::Position, SnapshotStrategy>(DeliveryFixture::MANUAL)
            .unwrap();

        client_sender
            .submit(&client::Position {
                entity_id: 77,
                text: "sibling-ready".into(),
            })
            .unwrap();
        if mode == "close-sibling" {
            client_sender.flush_delivery().unwrap();
        }

        provider_sender
            .submit(&Location {
                at: Point { x: 5, y: 6 },
                entity_id: 99,
            })
            .unwrap();
        queue.deliver();

        match mode {
            "close-self" => {
                assert_eq!(released.borrow().len(), 1);
                assert!(
                    locations.borrow().is_empty(),
                    "closed route selection must be discarded"
                );
                client_sender.flush_delivery().unwrap();
                queue.deliver();
                assert_eq!(*positions.borrow(), [77]);
            }
            "disconnect" => {
                assert_eq!(released.borrow().len(), 1);
                assert!(locations.borrow().is_empty());
                assert!(positions.borrow().is_empty());
                assert_eq!(near.delivery_stats::<ReentrantStrategy>().unwrap(), None);
            }
            "close-sibling" => {
                assert!(
                    positions.borrow().is_empty(),
                    "sibling closed during select must not deliver stale frame in same select pass"
                );
                assert_eq!(
                    near.delivery_stats::<SnapshotStrategy>()
                        .unwrap()
                        .unwrap()
                        .pending_keys,
                    0
                );
            }
            _ => unreachable!(),
        }
    }
}

#[derive(Debug)]
struct FifoOrderedFactory {
    fragment_bytes: usize,
}

struct FifoOrderedStrategy {
    fragment_bytes: usize,
    ready: Vec<usize>,
    cursor: usize,
}

impl duplex_transport::OrderedStrategyFactory for FifoOrderedFactory {
    fn create(&self) -> Box<dyn duplex_transport::OrderedStrategy> {
        Box::new(FifoOrderedStrategy {
            fragment_bytes: self.fragment_bytes,
            ready: Vec::new(),
            cursor: 0,
        })
    }
}

impl duplex_transport::OrderedStrategy for FifoOrderedStrategy {
    fn target_bytes(&self) -> usize {
        self.fragment_bytes
    }

    fn flush_threshold(&self, _pending_bytes: usize) -> usize {
        self.fragment_bytes
    }

    fn begin(&mut self, ready: &[usize], _queues: &dyn duplex_transport::OrderedQueues) {
        self.ready.clear();
        self.ready.extend_from_slice(ready);
        self.cursor = 0;
    }

    fn plan(
        &mut self,
        queues: &dyn duplex_transport::OrderedQueues,
        grants: &mut Vec<duplex_transport::OutboxGrant>,
    ) -> bool {
        grants.clear();
        while let Some(&outbox) = self.ready.get(self.cursor) {
            if let Some(bundle) = queues.front_bundle(outbox) {
                grants.push(duplex_transport::OutboxGrant::single_frame(
                    outbox,
                    bundle,
                    self.fragment_bytes,
                ));

                return true;
            }

            self.cursor += 1;
        }

        false
    }

    fn exclude(&mut self, outbox: usize) {
        self.ready.retain(|&index| index != outbox);
    }

    fn commit(&mut self, _queues: &dyn duplex_transport::OrderedQueues) {}

    fn reset(&mut self) {
        self.ready.clear();
        self.cursor = 0;
    }
}

#[test]
fn should_run_requests_streams_fragmentation_and_snapshots_with_a_custom_ordered_strategy() {
    use duplex_test_support::fixtures::calculator_client;
    use duplex_test_support::fixtures::calculator_provider::{Add, Count, Phase};
    use duplex_test_support::future::Executor;
    use duplex_transport::TransportOptions;

    let client_options = TransportOptions::new().with_ordered_strategy(FifoOrderedFactory {
        fragment_bytes: 512,
    });
    let provider_options = TransportOptions::new().with_ordered_strategy(FifoOrderedFactory {
        fragment_bytes: 512,
    });
    let (client_transport, provider_transport, queue) =
        Memory::create_transports_with_options(client_options, provider_options);

    let calculator = duplex_provider::Provider::<Calculator, Memory>::new(
        &provider_transport,
        ChannelOptions::default(),
    )
    .listen()
    .unwrap();
    let user =
        duplex_client::Client::<User, Memory>::new(&client_transport, ChannelOptions::default())
            .open(&())
            .unwrap();
    let tracker = duplex_provider::Provider::<Tracker, Memory>::new(
        &provider_transport,
        ChannelOptions::default(),
    )
    .listen()
    .unwrap();
    let observer = duplex_client::Client::<Observer, Memory>::new(
        &client_transport,
        ChannelOptions::default(),
    )
    .open(&())
    .unwrap();

    let tasks = duplex_test_support::TaskQueue::default();
    let stream_tasks = tasks.clone();

    calculator.handle::<Add>(|request, responder, _| responder.respond(request.a + request.b));
    calculator.handle::<Count>(move |request, responder, _| {
        let mut writer = responder.start(Phase::Active);
        let items: Vec<u32> = (1..=request.to).collect();
        let total = u64::from(request.to);

        stream_tasks.spawn(async move {
            let _ = writer.send_all(items).await;

            writer.end(total);
        });
    });

    let (logs, record_log) = Recorder::create();

    calculator.subscribe::<Log>(move |msg, _| record_log(msg.text.len()));

    let (positions, record_pos) = Recorder::create();

    observer.subscribe::<client::Location>(move |msg, _| record_pos(msg.entity_id));

    queue.deliver();

    provider_transport
        .register_strategy(SnapshotStrategy::new(DeliveryFixture::LIMITS))
        .unwrap();

    let tracker_sender = tracker.sender().unwrap();

    tracker_sender
        .bind_delivery::<Location, SnapshotStrategy>(DeliveryFixture::MANUAL)
        .unwrap();

    // 1. Unary request
    let sum = user.send(&calculator_client::Add { a: 20, b: 22 }).unwrap();

    // 2. Fragmented notification (> 512B fragment size)
    user.send(&calculator_client::Log {
        text: "x".repeat(2_000).into(),
    })
    .unwrap();

    // 3. Stream response (packed items)
    let mut stream = user.send(&calculator_client::Count { to: 5 }).unwrap();

    // 4. Snapshot notification
    tracker_sender
        .submit(&Location {
            at: Point { x: 1, y: 2 },
            entity_id: 42,
        })
        .unwrap();
    tracker_sender.flush_delivery().unwrap();

    tasks.run(&queue);
    queue.deliver();
    tasks.run(&queue);

    assert_eq!(Executor::poll_ready_output(sum), Ok(42));
    assert_eq!(*logs.borrow(), [2_000]);
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Ok(calculator_client::Phase::Active)
    );

    let received: Vec<_> = (0..5)
        .map(|_| Executor::poll_ready_output(stream.next()))
        .collect();

    assert_eq!(
        received,
        [
            Some(Ok(1)),
            Some(Ok(2)),
            Some(Ok(3)),
            Some(Ok(4)),
            Some(Ok(5))
        ]
    );
    assert_eq!(Executor::poll_ready_output(stream.end()), Ok(5));
    assert_eq!(*positions.borrow(), [42]);
}
