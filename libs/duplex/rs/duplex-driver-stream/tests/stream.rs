use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Driver, Error, ErrorCode};
use duplex_driver_stream::{PortDriver, StreamDriver};
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::login_provider::ServiceRouter;
use duplex_test_support::fixtures::{
    Adder, Directory, calculator_client, calculator_provider, create_credentials, login_client,
    login_provider,
};
use duplex_test_support::local::run_local;

use crate::support::stream::{
    BreakableWriter, SETTLE_DELAY, STREAM_BYTES, create_pair, create_pair_with_stoppable_provider,
    create_transports,
};

#[test]
fn should_reply_to_a_request_over_the_stream() {
    run_local(async {
        let (user, _calculator) = create_pair();
        let sum = user
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(5));
    });
}

#[test]
fn should_carry_batches_larger_than_the_stream_buffer() {
    run_local(async {
        let (user, _calculator) = create_pair();
        let sums: Vec<_> = (0..200)
            .map(|a| {
                user.send(&calculator_client::Add { a, b: a })
                    .expect("the request is sent")
            })
            .collect();
        let mut replies = Vec::new();

        for sum in sums {
            replies.push(sum.await);
        }

        assert_eq!(replies, (0..200).map(|a| Ok(a * 2)).collect::<Vec<_>>());
    });
}

#[test]
fn should_close_when_the_stream_ends() {
    run_local(async {
        let (stream, other_end) = tokio::io::duplex(STREAM_BYTES);
        let (reader, writer) = tokio::io::split(stream);
        let transport = StreamDriver::create_transport(reader, writer);
        let user = Channel::<calculator_client::User, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        );

        drop(other_end);
        tokio::time::sleep(SETTLE_DELAY).await;
        assert_eq!(user.close_reason(), Some(ErrorCode::ConnectionLoss));
    });
}

#[test]
fn should_signal_its_disconnect_when_the_stream_ends() {
    run_local(async {
        let (stream, other_end) = tokio::io::duplex(STREAM_BYTES);
        let (reader, writer) = tokio::io::split(stream);
        let transport = StreamDriver::create_transport(reader, writer);
        let disconnect = transport.driver().disconnect_event();

        assert!(
            tokio::time::timeout(SETTLE_DELAY, transport.driver().disconnect_event())
                .await
                .is_err(),
            "the stream is open"
        );
        drop(other_end);
        tokio::time::timeout(Duration::from_secs(5), disconnect)
            .await
            .expect("the disconnect is signalled");
        tokio::time::timeout(
            Duration::from_secs(5),
            transport.driver().disconnect_event(),
        )
        .await
        .expect("a later wait completes at once");
    });
}

#[test]
fn should_carry_the_channels_of_two_protocols_over_one_stream() {
    run_local(async {
        let (near, far) = create_transports();
        let user = Channel::<calculator_client::User, _>::new(
            &near,
            ChannelOptions::without_health_checks(),
        );
        let member = Channel::<login_client::Member, _>::open(
            &near,
            ChannelOptions::without_health_checks(),
            &create_credentials(),
        )
        .expect("the login channel writes its opening credentials");
        let calculator = Channel::<calculator_provider::Calculator, _>::new(
            &far,
            ChannelOptions::without_health_checks(),
        );

        Adder.attach(&calculator);

        let service = Channel::<login_provider::Service, _>::new(
            &far,
            ChannelOptions::without_health_checks(),
        );

        Directory.attach(&service);

        let (sum, name) = tokio::join!(
            user.send(&calculator_client::Add { a: 2, b: 3 })
                .expect("the request is sent"),
            member
                .send(&login_client::Whoami {})
                .expect("the request is sent")
        );

        assert_eq!(sum, Ok(5));
        assert_eq!(name, Ok("ada".to_owned()));
        assert_eq!(
            match member.state() {
                duplex_core::ConnectionState::Active(active) => {
                    active.ack().map(|ack| ack.greeting.clone())
                }
                _ => None,
            },
            Some("hello, ada".to_owned())
        );
    });
}

#[test]
fn should_serve_from_a_channel_spawned_onto_another_thread() {
    run_local(async {
        let (near_transport, far_transport) = create_transports();
        let user = Channel::<calculator_client::User, _>::new(
            &near_transport,
            ChannelOptions::without_health_checks(),
        );
        let mut spawned_thread = None;
        let relay = far_transport.spawn::<calculator_provider::Calculator>(|port| {
            spawned_thread = Some(std::thread::spawn(move || {
                run_local(async {
                    let transport = PortDriver::create_transport(port);
                    let calculator = Channel::<calculator_provider::Calculator, _>::new(
                        &transport,
                        ChannelOptions::without_health_checks(),
                    );

                    Adder.attach(&calculator);

                    calculator.close_event().await
                })
            }));
        });
        let relay_task = tokio::task::spawn_local(relay);
        let sum = user
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        drop(far_transport);

        let close_reason = tokio::task::spawn_blocking(move || {
            spawned_thread
                .expect("the provider thread was spawned")
                .join()
                .expect("the provider thread does not panic")
        })
        .await
        .expect("the provider thread join task completes");

        relay_task
            .await
            .expect("the relay task finishes without panicking");
        assert_eq!(sum, Ok(5));
        assert_eq!(close_reason, ErrorCode::ConnectionLoss);
    });
}

#[test]
fn should_close_a_spawned_channel_for_both_peers_with_the_transports_reason() {
    run_local(async {
        let (near_transport, far_transport) = create_transports();
        let user = Channel::<calculator_client::User, _>::new(
            &near_transport,
            ChannelOptions::without_health_checks(),
        );
        let mut spawned_thread = None;
        let relay = far_transport.spawn::<calculator_provider::Calculator>(|port| {
            spawned_thread = Some(std::thread::spawn(move || {
                run_local(async {
                    let transport = PortDriver::create_transport(port);
                    let calculator = Channel::<calculator_provider::Calculator, _>::new(
                        &transport,
                        ChannelOptions::without_health_checks(),
                    );
                    let ends = Rc::new(RefCell::new(Vec::new()));
                    let recorded_ends = Rc::clone(&ends);

                    calculator
                        .subscribe_close(move |end| recorded_ends.borrow_mut().push(end.reason()));
                    Adder.attach(&calculator);
                    calculator.close_event().await;

                    ends.take()
                })
            }));
        });
        let relay_task = tokio::task::spawn_local(relay);
        let sum = user
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        far_transport.close_all(ErrorCode::Denial);

        let user_close_reason = user.close_event().await;
        let spawned_ends = tokio::task::spawn_blocking(move || {
            spawned_thread
                .expect("the provider thread was spawned")
                .join()
                .expect("the provider thread does not panic")
        })
        .await
        .expect("the provider thread join task completes");

        relay_task
            .await
            .expect("the relay task finishes without panicking");
        assert_eq!(sum, Ok(5));
        assert_eq!(
            (user_close_reason, spawned_ends.first().copied()),
            (ErrorCode::Denial, Some(ErrorCode::Denial))
        );
    });
}

#[test]
fn should_serve_connections_on_the_threads_of_a_worker_pool() {
    run_local(async {
        let worker_pool =
            std::sync::Arc::new(duplex_tokio::WorkerPool::start(2).expect("the threads start"));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("it listens");
        let address = listener.local_addr().expect("an address");
        let (thread_id_sender, mut served_threads) = tokio::sync::mpsc::unbounded_channel();
        let serving_task = {
            let worker_pool = std::sync::Arc::clone(&worker_pool);

            tokio::spawn(async move {
                worker_pool
                    .serve_tcp(listener, move |stream| {
                        let thread_id_sender = thread_id_sender.clone();

                        async move {
                            let _ = thread_id_sender.send(std::thread::current().id());
                            let transport =
                                StreamDriver::from_tcp(stream).expect("the connection is set up");
                            let calculator = Channel::<calculator_provider::Calculator, _>::new(
                                &transport,
                                ChannelOptions::without_health_checks(),
                            );

                            Adder.attach(&calculator);
                            calculator.close_event().await;
                        }
                    })
                    .await;
            })
        };
        let mut users = Vec::new();

        for _ in 0..4 {
            let stream = tokio::net::TcpStream::connect(address)
                .await
                .expect("it connects");
            let transport = StreamDriver::from_tcp(stream).expect("the connection is set up");

            users.push(Channel::<calculator_client::User, _>::new(
                &transport,
                ChannelOptions::without_health_checks(),
            ));
        }

        for (a, user) in (0i64..).zip(&users) {
            let sum = user
                .send(&calculator_client::Add { a, b: 1 })
                .expect("the request is sent")
                .await;

            assert_eq!(sum, Ok(a + 1));
        }

        let mut seen_threads = std::collections::HashSet::new();

        for _ in 0..4 {
            seen_threads.insert(
                served_threads
                    .recv()
                    .await
                    .expect("each connection is served"),
            );
        }

        assert_eq!(seen_threads.len(), 2);
        assert!(!seen_threads.contains(&std::thread::current().id()));
        serving_task.abort();
    });
}

#[test]
fn should_reject_messages_while_a_peer_that_stopped_reading_holds_the_buffer_limit() {
    run_local(async {
        let stopped = Rc::new(Cell::new(false));
        let (user, _calculator) = create_pair_with_stoppable_provider(&stopped);
        let sum = user
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(5));
        stopped.set(true);

        let log = calculator_client::Log {
            text: Cow::Owned("x".repeat(1 << 20)),
        };
        let mut sent_logs = 0;

        let send_result = loop {
            if let Err(error) = user.send(&log) {
                break Err(error);
            }

            if sent_logs == 64 {
                break Ok(());
            }

            sent_logs += 1;
            tokio::time::sleep(Duration::from_millis(1)).await;
        };

        assert_eq!(send_result, Err(Error::Rejection(ErrorCode::Overload)));
        assert!(user.driver().queued_bytes() <= 18 << 20);
    });
}

#[test]
fn should_take_messages_past_the_buffer_limit_while_the_peer_reads_them() {
    run_local(async {
        let (user, _calculator) = create_pair();
        let log = calculator_client::Log {
            text: Cow::Owned("x".repeat(1 << 20)),
        };

        let mut most_queued_bytes = 0;

        for _ in 0..24 {
            assert_eq!(user.send(&log), Ok(()));
            tokio::task::yield_now().await;
            most_queued_bytes = most_queued_bytes.max(user.driver().queued_bytes());

            while user.driver().queued_bytes() > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }

        assert!(most_queued_bytes > 0);
        assert_eq!(user.driver().queued_bytes(), 0);
    });
}

#[test]
fn should_hold_no_queued_bytes_after_a_failed_write() {
    run_local(async {
        let (reader, _peer) = tokio::io::duplex(STREAM_BYTES);
        let writer = BreakableWriter {
            broken: Rc::new(Cell::new(false)),
            waker: Rc::default(),
        };
        let (broken, waker) = (Rc::clone(&writer.broken), Rc::clone(&writer.waker));
        let transport = StreamDriver::create_transport(reader, writer);
        let user = Channel::<calculator_client::User, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        );
        let log = calculator_client::Log {
            text: Cow::Borrowed("x"),
        };

        for _ in 0..3 {
            assert_eq!(user.send(&log), Ok(()));
            tokio::time::sleep(SETTLE_DELAY).await;
        }

        let stalled_bytes = user.driver().queued_bytes();

        broken.set(true);
        if let Some(waker) = waker.borrow_mut().take() {
            waker.wake();
        }

        tokio::time::sleep(SETTLE_DELAY).await;

        assert!(stalled_bytes > 0);
        assert_eq!(user.driver().queued_bytes(), 0);
    });
}
