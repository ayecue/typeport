use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_client::Client;
use duplex_core::{ErrorCode, Role};
use duplex_event_log::EventKind;
use duplex_provider::Provider;
use duplex_provider_strategy::{Delivery as _, Sender as _};
use duplex_strategy_snapshot::SnapshotStrategy;
use duplex_test_support::Recorder;
use duplex_test_support::binary::{BinaryCodec, FixtureFile, Hex};
use duplex_test_support::fixtures::calculator_client::{Add, Confirm, Count, User};
use duplex_test_support::fixtures::calculator_provider::{self, Calculator};
use duplex_test_support::fixtures::tracking_provider::{Notice, Status, Tracker};
use duplex_test_support::future::Executor;
use duplex_transport::{Driver, Error, FailureCategory, Submission};

use crate::support::binary::{ALIASED_BATCH, BATCH};
use crate::support::collectors::{Collectors, Transcript};
use crate::support::delivery::DeliveryFixture;
use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};
use crate::support::relay::RelayedProvider;
use crate::support::security::SECURE_FIXTURES;
use crate::support::teardown::TeardownFixture;
use crate::support::{CONNECTION, CalculatorFixture};

#[test]
fn should_preserve_records_calls_and_deadlines_with_each_collector_selection() {
    for secure in [false, true] {
        Collectors::check_parity(|selection| {
            let (options, config) = selection.create_options(2);
            let [client, provider] = Transcript::create_pair(options, secure);
            let user = Client::<User, _>::new(&client, config.clone())
                .connect()
                .unwrap();
            let calculator = Provider::<Calculator, _>::new(&provider, config)
                .listen()
                .unwrap();
            let client_readers = selection.check_readers(&client, &*user);
            let provider_readers = selection.check_readers(&provider, &*calculator);
            let (callbacks, record) = Recorder::create();
            let log = record.clone();

            calculator.subscribe::<calculator_provider::Log>(move |msg, _| {
                assert_eq!(msg.text, "adding");
                log("log");
            });

            let add = record.clone();

            calculator.handle(move |msg: calculator_provider::Add, response, _| {
                add("add");
                response.respond(msg.a + msg.b);
            });

            let confirm = record.clone();

            user.handle(move |msg: Confirm<'static>, response, _| {
                confirm("confirm");
                response.respond(msg.question == "continue?");
            });

            let (responders, store) = Recorder::create();

            calculator.handle(move |_: calculator_provider::Count, response, _| store(response));

            let close = record.clone();

            user.subscribe_close(move |_| close("client close"));
            calculator.subscribe_close(move |_| record("provider close"));

            let mut trace = Transcript::default();

            trace.deliver(&client, &provider);
            if secure {
                for (index, name) in SECURE_FIXTURES.iter().enumerate() {
                    assert_eq!(
                        trace.records[index].1,
                        Hex::parse(&FixtureFile::get(name)),
                        "{name}"
                    );
                }
            }

            for name in [BATCH, ALIASED_BATCH] {
                let start = trace.records.len();

                user.send(&CalculatorFixture::create_log("adding")).unwrap();
                trace.deliver(&client, &provider);
                assert_eq!(trace.records.len(), start + 1);
                if !secure {
                    assert_eq!(
                        trace.records[start].1,
                        Hex::parse(&FixtureFile::get(name)),
                        "{name}"
                    );
                }
            }

            let sum = user.send(&Add { a: 2, b: 3 }).unwrap();
            let confirmation = calculator
                .send(&calculator_provider::Confirm {
                    question: "continue?".into(),
                })
                .unwrap();

            trace.deliver(&client, &provider);
            assert_eq!(Executor::poll_ready_output(sum), Ok(5));
            assert_eq!(Executor::poll_ready_output(confirmation), Ok(true));

            let advance = |millis| {
                for transport in [&client, &provider] {
                    transport
                        .driver()
                        .scheduler()
                        .advance(Duration::from_millis(millis));
                }
            };
            let mut first = user.send(&Count { to: 1 }).unwrap();

            trace.deliver(&client, &provider);
            advance(100);

            let mut second = user.send(&Count { to: 2 }).unwrap();

            trace.deliver(&client, &provider);
            advance(900);
            trace.deliver(&client, &provider);
            assert_eq!(
                Executor::poll_ready_output(first.start()),
                Err(Error::Rejection(ErrorCode::Timeout))
            );
            assert!(Executor::poll(&mut pin!(second.start())).is_pending());
            assert!(responders.borrow()[0].is_complete());
            assert!(!responders.borrow()[1].is_complete());
            advance(100);
            trace.deliver(&client, &provider);
            assert_eq!(
                Executor::poll_ready_output(second.start()),
                Err(Error::Rejection(ErrorCode::Timeout))
            );
            assert!(responders.borrow()[1].is_complete());

            client.downgrade().handle_disconnect();
            provider.downgrade().handle_disconnect();
            trace.deliver(&client, &provider);
            assert_eq!(user.close_reason(), Some(ErrorCode::ConnectionLoss));
            assert_eq!(calculator.close_reason(), Some(ErrorCode::ConnectionLoss));
            assert_eq!(
                *callbacks.borrow(),
                [
                    "log",
                    "log",
                    "add",
                    "confirm",
                    "client close",
                    "provider close"
                ]
            );
            for (role, transport, readers) in [
                (Role::Client, &client, client_readers),
                (Role::Provider, &provider, provider_readers),
            ] {
                if let Some(reader) = readers.transport {
                    let sample = reader.read();
                    let sent = trace.records.iter().filter(|(sender, _)| *sender == role);

                    assert_eq!(sample.records_submitted, sent.clone().count() as u64);
                    assert_eq!(
                        sample.bytes_submitted,
                        sent.map(|(_, batch)| batch.len() as u64).sum::<u64>()
                    );
                    assert_eq!(sample.records_completed, None);
                    assert_eq!(sample.submission_failures, None);
                    assert_eq!(sample.state, duplex_metrics_transport::SampleState::End);
                }

                if let Some(reader) = readers.channel {
                    let sample = reader.read();

                    assert_eq!(sample.role, role);
                    assert_eq!((sample.sessions_started, sample.sessions_ended), (1, 1));
                    assert_eq!(sample.state, duplex_metrics_channel::SampleState::End);
                }

                if let Some(mut log) = readers.log {
                    assert!(log.is_finished());
                    assert_eq!((log.unread_events(), log.lost_events()), (2, 2));
                    assert_eq!(log.end_details(), transport.end_details());
                    assert_eq!(
                        log.read(2)[1].kind,
                        EventKind::TransportEnd(transport.end_details().unwrap())
                    );
                }
            }

            trace
        });
    }
}

#[test]
fn should_preserve_pressure_and_teardown_with_each_collector_selection() {
    Collectors::check_parity(|selection| {
        let (options, config) = selection.create_options(2);
        let frames = Rc::default();
        let (transport, clock) =
            LifecycleDriver::create_with_options(Rc::default(), Rc::clone(&frames), options);
        let tracker = Provider::<Tracker, _>::new(&transport, config)
            .listen()
            .unwrap();
        let readers = selection.check_readers(&transport, &*tracker);
        let driver = transport.driver();
        let weak = transport.downgrade();

        LifecycleDriver::drain_tasks(&clock);
        driver.open_tracking(7);
        LifecycleDriver::drain_tasks(&clock);
        assert!(tracker.connection().is_some());

        let handshake = frames.take();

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
                text: "expired".into(),
            })
            .unwrap();
        driver.set_pressure(MAX_BUFFERED_BYTES);
        updates.flush_delivery().unwrap();
        LifecycleDriver::drain_tasks(&clock);
        clock.advance(DeliveryFixture::MANUAL.max_age);
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(
            transport
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .expired,
            1
        );
        assert_eq!(
            tracker.send(&Notice {
                text: "rejected".into()
            }),
            Err(Error::Rejection(ErrorCode::Overload))
        );

        let responses = [1, 2].map(RelayedProvider::create_response);
        let batch = CalculatorFixture::create_batch(Role::Provider, CONNECTION, responses.to_vec());
        let (mut relay, mut sender, mut receiver) =
            RelayedProvider::spawn_with_batch(&transport, &batch);

        assert!(Executor::poll(&mut pin!(sender.flush())).is_pending());

        let request = CalculatorFixture::create_batch(
            Role::Client,
            CONNECTION,
            vec![CalculatorFixture::create_add_request(1, 1, 1)],
        )
        .encode();

        weak.receive(request.clone());
        assert!(Executor::poll(&mut relay).is_pending());
        assert!(driver.reads_paused());
        assert_eq!(
            Executor::poll(&mut pin!(receiver.receive())),
            Poll::Ready(Some(request))
        );
        assert!(Executor::poll(&mut relay).is_pending());
        assert!(!driver.reads_paused());
        assert!(frames.borrow().is_empty());

        driver.set_submit_hook(|_, _| Submission::Pending);
        driver.set_pressure(0);
        weak.resume_writes();
        LifecycleDriver::drain_tasks(&clock);
        assert!(Executor::poll(&mut relay).is_pending());
        assert!(Executor::poll(&mut pin!(sender.flush())).is_pending());

        let sequence = driver.sequence();

        weak.complete_write(sequence);
        assert_eq!(
            Executor::poll(&mut pin!(sender.flush())),
            Poll::Ready(Ok(()))
        );
        weak.resume_writes();
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(*frames.borrow(), responses.map(|frame| (CONNECTION, frame)));

        tracker.subscribe_close(|_| panic!("close callback"));

        let accepted = Notice {
            text: "accepted".into(),
        };

        tracker.send(&accepted).unwrap();
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(driver.sequence(), sequence + 1);
        assert_eq!(
            driver.message_bodies(),
            [BinaryCodec::encode_bytes(&accepted)]
        );

        let panic =
            TeardownFixture::catch(|| weak.fail_write(driver.sequence(), FailureCategory::Write));

        TeardownFixture::assert_message(&*panic, "close callback");
        weak.complete_write(driver.sequence());
        LifecycleDriver::drain_tasks(&clock);
        assert_eq!(driver.end_calls(), 1);
        assert_eq!(tracker.close_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(
            transport.end_details().unwrap().failure,
            Some(FailureCategory::Write)
        );
        assert!(Executor::poll(&mut relay).is_ready());
        if let Some(reader) = readers.transport {
            let sample = reader.read();

            assert_eq!(sample.read_pauses, 1);
            assert!(sample.capacity_requests > 0);
            assert_eq!(sample.records_completed, Some(sequence));
            assert_eq!(sample.submission_failures, Some(1));
            assert_eq!(sample.state, duplex_metrics_transport::SampleState::End);
            assert_eq!(sample.end_details, transport.end_details());
        }

        if let Some(reader) = readers.channel {
            let sample = reader.read();

            assert_eq!((sample.overload_returns, sample.overload_closes), (1, 0));
            assert_eq!(sample.state, duplex_metrics_channel::SampleState::End);
            assert_eq!(sample.close_reason, tracker.close_reason());
        }

        if let Some(log) = readers.log {
            assert!(log.is_finished());
            assert_eq!(log.end_details(), transport.end_details());
            assert_eq!((log.unread_events(), log.lost_events()), (2, 2));
        }

        (handshake, frames.take(), sequence)
    });
}
