use duplex_channel::{ChannelOptions, SendOptions};
use duplex_core::{ErrorCode, Role};
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::{Adder, calculator_client, calculator_provider};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::Bundle;

use crate::support::relay::{CALCULATOR_CHANNEL_ID, RelayFixture};
use crate::support::stream::StreamFixture;

#[test]
fn should_pause_the_coalesced_tail_until_the_relay_receipt() {
    use duplex_provider_driver_stream::{ProviderStream, StreamOptions};
    use tokio::io::AsyncWriteExt;
    use tokio::time::timeout;

    use crate::support::peer_close::{DEADLINE, PeerCloseFixture};
    use crate::support::stream::SETTLE_DELAY;

    LocalRuntime::run(async {
        let (reader, mut peer) = tokio::io::duplex(1024);
        let owner = ProviderStream::prepare(reader, tokio::io::sink(), StreamOptions::default());
        let mut port = None;
        let relay = duplex_relay::Relay::spawn_channel(
            owner.transport(),
            CALCULATOR_CHANNEL_ID,
            Role::Provider,
            |value| {
                port = Some(value);
            },
        );
        let (_sender, mut receiver) = port.unwrap().split();
        let task = tokio::task::spawn_local(relay);
        let mut bytes = PeerCloseFixture::encode_record(
            CALCULATOR_CHANNEL_ID,
            1,
            vec![PeerCloseFixture::create_log("x".repeat(256))],
        );
        let second = PeerCloseFixture::encode_record(
            CALCULATOR_CHANNEL_ID,
            1,
            vec![PeerCloseFixture::create_log("second")],
        );

        peer.write_all(&bytes[..1]).await.unwrap();

        let transport = owner.start().unwrap();

        tokio::task::yield_now().await;
        bytes.extend(second);
        peer.write_all(&bytes[1..]).await.unwrap();
        peer.shutdown().await.unwrap();

        let first = timeout(DEADLINE, receiver.take_pending())
            .await
            .unwrap()
            .unwrap();

        assert!(first.bytes().len() > 256);
        assert!(
            timeout(SETTLE_DELAY, transport.driver().await_disconnect())
                .await
                .is_err()
        );
        first.acknowledge();

        let next = timeout(DEADLINE, receiver.receive())
            .await
            .unwrap()
            .unwrap();

        assert!(next.len() < 256);
        timeout(DEADLINE, transport.driver().await_disconnect())
            .await
            .unwrap();
        timeout(DEADLINE, task).await.unwrap().unwrap();
    });
}

#[test]
fn should_relay_a_channel_between_two_transports_without_its_protocol() {
    LocalRuntime::run(async {
        let (user_side, client_transport) = StreamFixture::create_transports();
        let (provider_transport, calculator_side) = StreamFixture::create_transports();
        let mut calculator_channel =
            duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
                &calculator_side,
                ChannelOptions::without_health_checks(),
            );
        let user_channel = duplex_client::Client::<calculator_client::User, _>::new(
            &user_side,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();

        Adder.attach(&mut calculator_channel);

        let _calculator_channel = calculator_channel.listen().unwrap();

        let relay_task = RelayFixture::spawn(&client_transport, &provider_transport);
        let sum = user_channel
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(5));
        assert!(client_transport.has_channel(CALCULATOR_CHANNEL_ID, Role::Provider));
        assert!(!client_transport.has_channel(CALCULATOR_CHANNEL_ID, Role::Client));

        relay_task.abort();
    });
}

#[test]
fn should_serve_a_new_client_once_the_relayed_one_closes() {
    LocalRuntime::run(async {
        let (provider_transport, calculator_side) = StreamFixture::create_transports();
        let mut calculator_channel =
            duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
                &calculator_side,
                ChannelOptions::without_health_checks(),
            );

        Adder.attach(&mut calculator_channel);

        let _calculator_channel = calculator_channel.listen().unwrap();

        let (first_side, first_client) = StreamFixture::create_transports();
        let first_channel = duplex_client::Client::<calculator_client::User, _>::new(
            &first_side,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let first_relay = RelayFixture::spawn(&first_client, &provider_transport);
        let first_sum = first_channel
            .send(&calculator_client::Add { a: 1, b: 1 })
            .expect("the request is sent")
            .await;

        first_client.close_all(ErrorCode::ClosedChannel);

        let first_close_reason = first_channel.close_event().await;
        let _ = first_relay.await;
        let (second_side, second_client) = StreamFixture::create_transports();
        let second_channel = duplex_client::Client::<calculator_client::User, _>::new(
            &second_side,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let second_relay = RelayFixture::spawn(&second_client, &provider_transport);
        let second_sum = second_channel
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(
            (first_sum, first_close_reason, second_sum),
            (Ok(2), ErrorCode::ClosedChannel, Ok(5))
        );

        second_relay.abort();
    });
}

#[test]
fn should_relay_ordered_events_and_periodic_snapshots() {
    use duplex_core::Protocol;
    use duplex_test_support::fixtures::{tracking_client as client, tracking_provider as provider};

    LocalRuntime::run(async {
        let (source, left) = StreamFixture::create_transports();
        let (right, destination) = StreamFixture::create_transports();
        let bridge = RelayFixture::spawn_channel(&left, &right, client::Tracking::CHANNEL_ID);
        let tracker = duplex_provider::Provider::<provider::Tracker, _>::new(
            &destination,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let observer = duplex_client::Client::<client::Observer, _>::new(
            &source,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);

        tracker.handle::<provider::Echo>(|request, reply, _| reply.respond(request.value));

        let events = sender.clone();

        tracker.subscribe::<provider::Event>(move |event, _| {
            events.try_send(event.text.to_string()).unwrap();
        });
        tracker.subscribe::<provider::Position>(move |update, _| {
            sender.try_send(update.text.to_string()).unwrap();
        });

        let limits = SnapshotLimits {
            keys: 4,
            bytes: 512_000,
            update_bytes: 256_000,
        };

        source
            .register_strategy(SnapshotStrategy::new(limits))
            .unwrap();

        let options = SnapshotOptions {
            limits,
            interval: Some(std::time::Duration::from_millis(10)),
            max_age: std::time::Duration::from_secs(10),
        };

        assert!(observer.sender().is_err());

        let request = client::Echo { value: 3 };

        assert_eq!(observer.send(&request).unwrap().await, Ok(3));

        let delivery = observer.delivery().unwrap();

        delivery
            .bind::<client::Position, SnapshotStrategy>(options)
            .unwrap();

        let world = "w".repeat(1_048_576);
        let position = "p".repeat(200_000);

        observer
            .send(&client::Event {
                text: world.as_str().into(),
            })
            .unwrap();
        delivery
            .submit(&client::Position {
                entity_id: 1,
                text: "old".into(),
            })
            .unwrap();
        delivery
            .submit(&client::Position {
                entity_id: 1,
                text: position.as_str().into(),
            })
            .unwrap();
        observer
            .send_prompt(&client::Event {
                text: "input".into(),
            })
            .unwrap();
        for expected in [world, "input".into(), position] {
            let value = tokio::time::timeout(std::time::Duration::from_secs(3), receiver.recv())
                .await
                .unwrap();

            assert_eq!(value, Some(expected));
        }

        assert_eq!(observer.send(&request).unwrap().await, Ok(3));

        let stats = source
            .delivery_stats::<SnapshotStrategy>()
            .unwrap()
            .unwrap();

        assert_eq!(
            (stats.replaced, stats.committed, stats.pending_bytes),
            (1, 1, 0)
        );
        bridge.abort();
    });
}

#[test]
#[cfg(feature = "security")]
fn should_schedule_snapshots_over_an_encrypted_relay() {
    use std::time::Duration;

    use duplex_client_driver_stream::ClientStream;
    use duplex_core::Protocol;
    use duplex_event_log::{EventLogExt, EventLogOptions, LogLevel};
    use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
    use duplex_provider_driver_stream::{ProviderStream, StreamOptions};
    use duplex_test_support::fixtures::{tracking_client as client, tracking_provider as provider};
    use duplex_transport::{Security, SecurityRole, TransportOptions};

    LocalRuntime::run(async {
        let (near, far) = tokio::io::duplex(1024);
        let (reader, writer) = tokio::io::split(near);
        let monitoring = TransportOptions::new()
            .with_metrics()
            .with_logger(LogLevel::Information, 2)
            .unwrap();
        let source = ClientStream::prepare(
            reader,
            writer,
            StreamOptions::from(monitoring.clone())
                .with_security(Security::new(SecurityRole::Initiator)),
        )
        .start()
        .unwrap();
        let (reader, writer) = tokio::io::split(far);
        let left = ProviderStream::prepare(
            reader,
            writer,
            StreamOptions::from(monitoring).with_security(Security::new(SecurityRole::Responder)),
        )
        .start()
        .unwrap();
        let (right, destination) = StreamFixture::create_transports();
        let bridge = RelayFixture::spawn_channel(&left, &right, client::Tracking::CHANNEL_ID);
        let options = ChannelOptions::without_health_checks();
        let tracker =
            duplex_provider::Provider::<provider::Tracker, _>::new(&destination, options.clone())
                .listen()
                .unwrap();
        let observer = duplex_client::Client::<client::Observer, _>::new(&source, options.clone())
            .connect()
            .unwrap();
        let mut calculator = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            &left,
            options.clone(),
        );
        let user = duplex_client::Client::<calculator_client::User, _>::new(&source, options)
            .connect()
            .unwrap();

        Adder.attach(&mut calculator);

        let calculator = calculator.listen().unwrap();
        let received = std::rc::Rc::new(std::cell::Cell::new(0));
        let logs = received.clone();

        calculator.subscribe::<calculator_provider::Log>(move |_, _| logs.set(logs.get() + 1));
        tracker.handle::<provider::Echo>(|request, reply, _| reply.respond(request.value));

        let (sender, mut receiver) = tokio::sync::mpsc::channel(24);
        let updates = sender.clone();

        tracker.subscribe::<provider::Position>(move |update, _| {
            updates.try_send(Some(update.entity_id)).unwrap();
        });
        tracker.subscribe::<provider::Event>(move |_, _| sender.try_send(None).unwrap());

        let add = calculator_client::Add { a: 1, b: 2 };
        let echo = client::Echo { value: 7 };

        assert_eq!(user.send(&add).unwrap().await, Ok(3));
        assert_eq!(observer.send(&echo).unwrap().await, Ok(7));

        let limits = SnapshotLimits {
            keys: 4,
            bytes: 200_000,
            update_bytes: 50_000,
        };

        source
            .register_strategy(SnapshotStrategy::new(limits))
            .unwrap();

        let delivery = observer.delivery().unwrap();

        delivery
            .bind::<client::Position, SnapshotStrategy>(SnapshotOptions {
                limits,
                interval: None,
                max_age: Duration::from_secs(10),
            })
            .unwrap();

        let text = "x".repeat(100_000);
        let send = |index: u32| {
            let options = SendOptions {
                bundle: Some(Bundle::Key(index % 3)),
            };

            observer
                .send_with(
                    &client::Event {
                        text: text.as_str().into(),
                    },
                    options,
                )
                .unwrap();
            user.send_with(
                &calculator_client::Log {
                    text: text.as_str().into(),
                },
                options,
            )
            .unwrap();
        };

        for index in 0..4 {
            send(index);
        }

        for entity_id in 0..4 {
            delivery
                .submit(&client::Position {
                    entity_id,
                    text: text[..40_000].into(),
                })
                .unwrap();
        }

        delivery.flush().unwrap();

        let mut keys = Vec::new();
        let mut events = 0;

        while events < 20 {
            match tokio::time::timeout(Duration::from_secs(5), receiver.recv())
                .await
                .unwrap()
                .unwrap()
            {
                Some(key) => keys.push(key),
                None => {
                    if events < 16 {
                        send(events + 4);
                    }

                    events += 1;
                    if events == 16 {
                        assert_eq!(keys, [0, 1, 2, 3]);
                    }
                }
            }
        }

        assert_eq!(
            source
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .pending_bytes,
            0
        );
        assert_eq!(user.send(&add).unwrap().await, Ok(3));
        assert_eq!(received.get(), 20);
        assert_eq!(observer.send(&echo).unwrap().await, Ok(7));

        let sent = source.metrics().unwrap().read();
        let relayed = left.metrics().unwrap().read();

        assert!(relayed.bytes_received >= 4_000_000);
        assert!(relayed.bytes_received <= sent.bytes_submitted);
        assert_eq!(relayed.invalid_batches, 0);
        assert_eq!(sent.gauges.unwrap().strategy_bytes, Ok(0));
        assert_eq!(source.take_log_reader().unwrap().unread_events(), 2);
        assert_eq!(left.take_log_reader().unwrap().unread_events(), 1);
        bridge.abort();
    });
}

#[test]
fn should_preserve_fragments() {
    LocalRuntime::run(async {
        for hops in 0..=2 {
            let (user_side, mut calculator_side) = StreamFixture::create_transports();
            let mut bridges = Vec::new();

            for _ in 0..hops {
                let (left, right) = StreamFixture::create_transports();
                let task = RelayFixture::spawn(&calculator_side, &left);

                bridges.push((task, calculator_side, left));
                calculator_side = right;
            }

            let calculator_channel =
                duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
                    &calculator_side,
                    ChannelOptions::without_health_checks(),
                )
                .listen()
                .unwrap();
            let user_channel = duplex_client::Client::<calculator_client::User, _>::new(
                &user_side,
                ChannelOptions::without_health_checks(),
            )
            .connect()
            .unwrap();
            let (sender, mut receiver) = tokio::sync::mpsc::channel(1);

            calculator_channel.subscribe::<calculator_provider::Log<'static>>(move |log, _next| {
                sender.try_send(log.text.to_owned()).unwrap();
            });

            for (index, size) in [
                100_usize, 65_530, 65_536, 96_000, 131_072, 200_000, 1_048_576,
            ]
            .into_iter()
            .enumerate()
            {
                let mut text = "0123456789abcdef".repeat(size.div_ceil(16));

                text.truncate(size);
                user_channel
                    .send_with(
                        &calculator_client::Log {
                            text: text.as_str().into(),
                        },
                        SendOptions {
                            bundle: Some(Bundle::Key(if index % 2 == 0 { 1 } else { 2 })),
                        },
                    )
                    .unwrap();

                let received =
                    tokio::time::timeout(std::time::Duration::from_secs(2), receiver.recv())
                        .await
                        .unwrap();

                assert_eq!(received, Some(text));
            }

            for (task, _, _) in bridges {
                task.abort();
            }
        }
    });
}
