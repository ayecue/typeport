use duplex_channel::{ChannelOptions, SendOptions};
use duplex_client::Client;
use duplex_client_strategy::{Delivery as _, Sender as _};
use duplex_client_strategy_snapshot::SnapshotExt as _;
use duplex_core::{ErrorCode, Role};
use duplex_provider::Provider;
use duplex_provider_strategy::{Delivery as _, Sender as _};
use duplex_provider_strategy_snapshot::SnapshotExt as _;
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotStrategy};
use duplex_test_support::fixtures::tracking_client::{self, Observer, Position};
use duplex_test_support::fixtures::tracking_provider::{Notice, Status, Tracker};
use duplex_test_support::{Memory, Recorder};
use duplex_transport::{Bundle, DeliveryStatus, Error};

use crate::support::delivery::DeliveryFixture;
use crate::support::strategy::{FirstValue, ReentrantStrategy};

#[test]
fn should_convert_a_provider_request_once_after_acceptance() {
    use duplex_test_support::future::Executor;

    use crate::support::inquiry::inquiry_v1_provider_migration::InquiryMigration1;
    use crate::support::inquiry::inquiry_v2_provider_migration::InquiryMigration2;
    use crate::support::inquiry::{
        CountConversions, First, inquiry_v1_client as first, inquiry_v3_provider as third,
    };

    let (near, far, queue) = Memory::create_transports();
    let options = ChannelOptions::without_health_checks();
    let client = Client::<first::Client, _>::new(&near, options.clone());
    let mut provider = Provider::<third::Provider, _>::new(&far, options);
    let conversions = CountConversions::default();

    First.attach(&mut provider);
    conversions.clone().attach(&mut provider);
    client.handle(|message: first::Confirm, response, _| response.respond(message.value == 19));

    let server = provider.listen().unwrap();
    let pending = server.send_prompt(&third::Confirm { value: 19 }).unwrap();

    assert_eq!(conversions.0.get(), 0);

    let _user = client.connect().unwrap();

    queue.deliver();
    assert!(!server.send_session().unwrap().native);
    assert_eq!(Executor::poll_ready_output(pending), Ok(true));
    assert_eq!(conversions.0.get(), 1);
}

#[test]
fn should_reject_a_send_when_validation_retires_the_session() {
    use crate::support::validation::ValidationNotice;

    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let previous = tracker.send_session().unwrap();

    observer.close(ErrorCode::ClosedChannel);

    let replacement = Client::<Observer, _>::new(
        &queue.transport(Role::Client),
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();

    assert_eq!(
        tracker.send(&ValidationNotice(queue.clone())),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );

    let current = tracker.send_session().unwrap();

    assert_eq!(current.connection, previous.connection);
    assert_ne!(current.generation, previous.generation);
    assert_eq!(replacement.connection(), tracker.connection());
}

#[test]
fn should_match_the_trace_in_both_directions_on_one_transport() {
    let turns: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("TYPEPORT_TESTS"),
        "/duplex/fixtures/delivery.json"
    )))
    .unwrap();
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let options = ChannelOptions::without_health_checks();
    let provider = Provider::<Tracker, _>::new(&queue.transport(Role::Client), options.clone())
        .listen()
        .unwrap();
    let reverse = Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
        .connect()
        .unwrap();

    queue.deliver();

    let outgoing = DeliveryFixture::record_updates(&tracker);
    let (incoming, record) = Recorder::create();
    let notices = record.clone();

    reverse.subscribe::<tracking_client::Notice>(move |msg, _| notices(msg.text.to_owned()));
    reverse.subscribe::<tracking_client::Status>(move |msg, _| record(msg.text.to_owned()));

    let client = observer.sender().unwrap();
    let server = provider.sender().unwrap();
    let limits = SnapshotLimits {
        keys: 6,
        bytes: 320,
        ..DeliveryFixture::LIMITS
    };

    client.register_snapshots(limits).unwrap();
    assert_eq!(server.register_snapshots(limits), Err(Error::Unavailable));

    let positions = client
        .bind_snapshot::<Position>(DeliveryFixture::MANUAL)
        .unwrap();
    let statuses = server
        .bind_snapshot::<Status>(DeliveryFixture::MANUAL)
        .unwrap();
    let submit = |pairs: &serde_json::Value| {
        for pair in pairs.as_array().unwrap() {
            let entity_id = serde_json::from_value(pair[0].clone()).unwrap();
            let text = pair[1].to_string();

            positions
                .submit(&Position {
                    entity_id,
                    text: text.clone().into(),
                })
                .unwrap();
            statuses
                .submit(&Status {
                    entity_id,
                    text: text.into(),
                })
                .unwrap();
        }
    };

    for turn in turns.as_array().unwrap() {
        submit(&turn["submissions"]);
        if let Some(value) = turn.get("prompt") {
            observer
                .send_prompt(&DeliveryFixture::create_event(&value.to_string()))
                .unwrap();
            provider
                .send_prompt(&Notice {
                    text: value.to_string().into(),
                })
                .unwrap();
        }

        if turn["flush"] == true {
            positions.flush().unwrap();
            statuses.flush().unwrap();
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

        assert_eq!(outgoing.take(), expected);
        assert_eq!(incoming.take(), expected);
    }

    let stats = queue
        .transport(Role::Client)
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap();

    assert_eq!(stats.pending_bytes, 0);
    assert_eq!(stats.committed, 14);
}

#[test]
fn should_revoke_every_handle_even_when_wire_ids_are_reused() {
    let (observer, tracker, queue) = Memory::create_pair::<Observer, Tracker>();

    assert!(matches!(observer.delivery(), Err(Error::Unavailable)));
    assert!(matches!(tracker.delivery(), Err(Error::Unavailable)));
    assert!(matches!(observer.sender(), Err(Error::Unavailable)));
    assert!(matches!(tracker.sender(), Err(Error::Unavailable)));
    queue.deliver();

    let old = tracker.sender().unwrap();
    let client = observer.sender().unwrap();

    old.register_snapshots(DeliveryFixture::LIMITS).unwrap();
    client.register_snapshots(DeliveryFixture::LIMITS).unwrap();

    let stale = old
        .bind_snapshot::<Status>(DeliveryFixture::MANUAL)
        .unwrap();
    let positions = client
        .bind_snapshot::<Position>(DeliveryFixture::MANUAL)
        .unwrap();
    let status = Status {
        entity_id: 7,
        text: "latest".into(),
    };
    let position = DeliveryFixture::create_position(7, "latest");

    stale.submit(&status).unwrap();
    positions.submit(&position).unwrap();

    let previous = tracker.send_session().unwrap();
    let raw = tracker.delivery().unwrap();

    observer.close(ErrorCode::ClosedChannel);
    queue.deliver();
    assert!(positions.submit(&position).is_err());
    assert!(positions.flush().is_err());
    assert!(positions.invalidate(7).is_err());
    assert!(old.session().is_err());

    let next = Client::<Observer, _>::new(
        &queue.transport(Role::Client),
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();

    queue.deliver();

    let current = tracker.send_session().unwrap();

    assert_eq!(current.connection, previous.connection);
    assert_ne!(current.generation, previous.generation);
    assert!(
        old.bind_snapshot::<Status>(DeliveryFixture::MANUAL)
            .is_err()
    );
    assert_eq!(
        old.clone()
            .bind_delivery::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL),
        Err(Error::Unavailable)
    );
    assert_eq!(
        old.register_strategy(FirstValue::default()),
        Err(Error::Unavailable)
    );
    assert_eq!(
        raw.bind::<Status, SnapshotStrategy>(DeliveryFixture::MANUAL),
        Err(Error::Unavailable)
    );

    let live = tracker
        .sender()
        .unwrap()
        .bind_snapshot::<Status>(DeliveryFixture::MANUAL)
        .unwrap();

    assert_eq!(live.submit(&status), Ok(DeliveryStatus::Stored));
    assert_eq!(stale.submit(&status), Err(Error::Unavailable));
    assert_eq!(stale.invalidate(7), Err(Error::Unavailable));
    assert_eq!(stale.flush(), Err(Error::Unavailable));
    assert_eq!(raw.submit(&status), Err(Error::Unavailable));
    assert_eq!(raw.invalidate::<Status>(7), Err(Error::Unavailable));
    assert_eq!(raw.flush(), Err(Error::Unavailable));
    queue.deliver();
    assert!(live.invalidate(7).unwrap());
    assert_eq!(next.connection(), tracker.connection());

    let stats = queue
        .transport(Role::Provider)
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap();

    assert_eq!(
        (stats.invalidated, stats.pending_bytes, stats.committed),
        (2, 0, 0)
    );
}

#[test]
fn should_validate_submissions_and_preserve_charges_with_either_sender_setting() {
    for skip_validation in [false, true] {
        let options = ChannelOptions {
            skip_validation,
            max_message: Some(32),
            ..ChannelOptions::default()
        };
        let (observer, tracker, queue) =
            Memory::create_connected_pair_with_options::<Observer, Tracker>(options);
        let client = observer.sender().unwrap();
        let provider = tracker.sender().unwrap();

        client.register_snapshots(DeliveryFixture::LIMITS).unwrap();
        provider
            .register_snapshots(DeliveryFixture::LIMITS)
            .unwrap();

        let positions = client
            .bind_snapshot::<Position>(DeliveryFixture::MANUAL)
            .unwrap();
        let statuses = provider
            .bind_snapshot::<Status>(DeliveryFixture::MANUAL)
            .unwrap();
        let position = DeliveryFixture::create_position(7, "ok");
        let status = Status {
            entity_id: 7,
            text: "ok".into(),
        };

        positions.submit(&position).unwrap();
        statuses.submit(&status).unwrap();

        let stats = || {
            [
                queue.transport(Role::Client),
                queue.transport(Role::Provider),
            ]
            .map(|transport| {
                transport
                    .delivery_stats::<SnapshotStrategy>()
                    .unwrap()
                    .unwrap()
            })
        };
        let before = stats();

        assert!(matches!(
            positions.submit(&DeliveryFixture::create_position(7, "")),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            statuses.submit(&Status {
                entity_id: 7,
                text: "".into()
            }),
            Err(Error::Invalid(_))
        ));
        assert_eq!(
            positions.submit(&Position {
                entity_id: 7,
                text: "x".repeat(40).into()
            }),
            Err(Error::Rejection(ErrorCode::Overload))
        );
        assert_eq!(
            statuses.submit(&Status {
                entity_id: 7,
                text: "x".repeat(40).into()
            }),
            Err(Error::Rejection(ErrorCode::Overload))
        );
        assert_eq!(stats(), before);
        positions.flush().unwrap();
        statuses.flush().unwrap();
        queue.deliver();
        for state in stats() {
            assert_eq!((state.committed, state.pending_bytes), (1, 0));
        }
    }
}

#[test]
fn should_expire_with_no_replay_of_rejected_output() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let received = DeliveryFixture::record_updates(&tracker);
    let client = observer.sender().unwrap();

    client.register_snapshots(DeliveryFixture::LIMITS).unwrap();

    let positions = client
        .bind_snapshot::<Position>(DeliveryFixture::MANUAL)
        .unwrap();

    positions
        .submit(&DeliveryFixture::create_position(1, "expires"))
        .unwrap();
    queue.stall(Role::Client, 16 << 20);
    positions.flush().unwrap();
    queue.advance(DeliveryFixture::MANUAL.max_age);
    queue.run_tasks();
    assert_eq!(
        positions.submit(&DeliveryFixture::create_position(1, "refused")),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(
        observer.send_prompt(&DeliveryFixture::create_event("blocked")),
        Err(Error::Rejection(ErrorCode::Overload))
    );

    let stats = queue
        .transport(Role::Client)
        .delivery_stats::<SnapshotStrategy>()
        .unwrap()
        .unwrap();

    assert_eq!((stats.expired, stats.pending_bytes), (1, 0));
    queue.resume(Role::Client);
    queue.notify_capacity(Role::Client);
    positions.flush().unwrap();
    queue.deliver();
    assert!(received.borrow().is_empty());
    observer
        .send(&DeliveryFixture::create_event("accepted"))
        .unwrap();
    queue.deliver();
    assert_eq!(*received.borrow(), ["accepted"]);
}

#[test]
fn should_support_custom_algorithms_from_both_roles() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let client = observer.sender().unwrap();
    let provider = tracker.sender().unwrap();

    client.register_strategy(FirstValue::until_flush()).unwrap();
    provider
        .register_strategy(FirstValue::until_flush())
        .unwrap();
    client.bind_delivery::<Position, FirstValue>(80).unwrap();
    provider.bind_delivery::<Status, FirstValue>(80).unwrap();

    let position = DeliveryFixture::create_position(1, "custom");
    let status = Status {
        entity_id: 1,
        text: "custom".into(),
    };

    client.submit(&position).unwrap();
    provider.submit(&status).unwrap();
    assert_eq!(
        client.submit(&position),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(
        provider.submit(&status),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    queue.deliver();
    client.flush_delivery().unwrap();
    provider.flush_delivery().unwrap();
    queue.deliver();
    for transport in [
        queue.transport(Role::Client),
        queue.transport(Role::Provider),
    ] {
        assert_eq!(
            transport.delivery_stats::<FirstValue>().unwrap(),
            Some((1, None))
        );
    }
}

#[test]
fn should_keep_ordered_bytes_identical_with_snapshots_installed() {
    let encode = |install: bool| {
        let options = ChannelOptions {
            bundle: Bundle::Key(4),
            ..ChannelOptions::without_health_checks()
        };
        let (observer, _tracker, queue) =
            Memory::create_connected_pair_with_options::<Observer, Tracker>(options);

        if install {
            let sender = observer.sender().unwrap();

            sender.register_snapshots(DeliveryFixture::LIMITS).unwrap();

            let binding = sender
                .bind_snapshot::<Position>(DeliveryFixture::MANUAL)
                .unwrap();

            binding
                .submit(&DeliveryFixture::create_position(1, "manual"))
                .unwrap();
        }

        observer
            .send(&DeliveryFixture::create_position(1, "ordered"))
            .unwrap();
        observer
            .send_with(
                &DeliveryFixture::create_event(&"x".repeat(160_000)),
                SendOptions {
                    bundle: Some(Bundle::Key(6)),
                },
            )
            .unwrap();
        observer
            .send_prompt(&DeliveryFixture::create_event("final"))
            .unwrap();
        queue.run_tasks();

        queue.take_batches()
    };
    let batches = encode(false);

    assert!(batches.len() >= 3);
    assert_eq!(encode(true), batches);
}

#[test]
fn should_preserve_committed_bind_when_releasing_a_sibling_retires_the_sender() {
    let (observer, _peer, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let transport = queue.transport(Role::Client);
    let options = ChannelOptions::without_health_checks();
    let provider = Provider::<Tracker, _>::new(&transport, options.clone())
        .listen()
        .unwrap();
    let _reverse = Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
        .connect()
        .unwrap();

    queue.deliver();

    let client = observer.sender().unwrap();
    let server = provider.sender().unwrap();
    let mut first = true;
    let mut sibling = Some(observer);
    let mut target = Some(provider);
    let strategy = ReentrantStrategy::default()
        .with_bind(move || {
            if !std::mem::take(&mut first) {
                sibling.take().unwrap().close(ErrorCode::ClosedChannel);
            }
        })
        .with_release(move || {
            if let Some(channel) = target.take() {
                channel.close(ErrorCode::ClosedChannel);
            }
        });

    transport.register_strategy(strategy).unwrap();
    client
        .bind_delivery::<Position, ReentrantStrategy>(())
        .unwrap();
    assert_eq!(
        server.bind_delivery::<Status, ReentrantStrategy>(()),
        Ok(())
    );
    assert!(server.session().is_err());
    assert!(client.session().is_err());
}

#[test]
fn should_resolve_overlapping_ids_against_the_local_peer_and_negotiated_minor() {
    use duplex_client_strategy::Catalog as OutgoingClient;
    use duplex_core::Message;
    use duplex_provider_strategy::Catalog as OutgoingProvider;
    use duplex_test_support::fixtures::tracking_provider::Location;

    let (observer, tracker, _queue) = Memory::create_connected_pair::<Observer, Tracker>();

    assert_eq!(Position::ID, Location::ID);
    assert!(OutgoingClient::<Observer>::contains::<Position>());
    assert!(OutgoingProvider::<Tracker>::contains::<Location>());

    let client = observer.sender().unwrap().session().unwrap();
    let provider = tracker.sender().unwrap().session().unwrap();

    client.verify_snapshot::<Position>().unwrap();
    provider.verify_snapshot::<Location>().unwrap();

    let mut target = client.target();

    target.minor = 0;
    assert!(
        duplex_client_strategy::Session::<Observer>::new(target)
            .verify_snapshot::<Position>()
            .is_err()
    );
    target = provider.target();
    target.native = false;
    assert!(
        duplex_provider_strategy::Session::<Tracker>::new(target)
            .verify_snapshot::<Location>()
            .is_err()
    );
}

#[test]
fn should_stop_before_encoding_when_snapshot_validation_retires_the_session() {
    use crate::support::delivery::ValidationStatus;

    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let sender = tracker.sender().unwrap();

    sender.register_snapshots(DeliveryFixture::LIMITS).unwrap();

    let binding = sender
        .bind_snapshot::<ValidationStatus>(DeliveryFixture::MANUAL)
        .unwrap();
    let previous = sender.session().unwrap().target();

    observer.close(ErrorCode::ClosedChannel);

    let replacement = Client::<Observer, _>::new(
        &queue.transport(Role::Client),
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();

    assert_eq!(
        binding.submit(&ValidationStatus(queue.clone())),
        Err(Error::Unavailable)
    );

    let current = tracker.send_session().unwrap();

    assert_eq!(current.connection, previous.connection);
    assert_ne!(current.generation, previous.generation);
    assert_eq!(replacement.connection(), tracker.connection());
    tracker
        .sender()
        .unwrap()
        .bind_snapshot::<Status>(DeliveryFixture::MANUAL)
        .unwrap();
}
