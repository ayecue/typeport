use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client_driver_stream::{ClientStream, StreamOptions};
use duplex_core::ErrorCode;
use duplex_event_log::{EventLogExt, EventLogOptions, LogLevel};
use duplex_metrics_transport::{TransportMetricsExt, TransportMetricsOptions};
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::login_provider::ServiceRouter;
use duplex_test_support::fixtures::{
    Adder, Directory, calculator_client, calculator_provider, login_client, login_provider,
};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Error};

use crate::support::pressure::DEADLINE;
use crate::support::stream::{BreakableWriter, SETTLE_DELAY, STREAM_BYTES, StreamFixture};

#[test]
fn should_reply_to_a_request_over_the_stream() {
    LocalRuntime::run(async {
        let (user, _calculator) = StreamFixture::create_pair(None);
        let sum = user
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(5));
    });
}

#[test]
fn should_carry_batches_larger_than_the_stream_buffer() {
    LocalRuntime::run(async {
        let (user, _calculator) = StreamFixture::create_pair(None);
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
    LocalRuntime::run(async {
        let (stream, other_end) = tokio::io::duplex(STREAM_BYTES);
        let (reader, writer) = tokio::io::split(stream);
        let transport = ClientStream::prepare(reader, writer, StreamOptions::default())
            .start()
            .unwrap();
        let user = duplex_client::Client::<calculator_client::User, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();

        drop(other_end);
        tokio::time::sleep(SETTLE_DELAY).await;
        assert_eq!(user.close_reason(), Some(ErrorCode::ConnectionLoss));
    });
}

#[test]
fn should_signal_its_disconnect_when_the_stream_ends() {
    LocalRuntime::run(async {
        let (stream, other_end) = tokio::io::duplex(STREAM_BYTES);
        let (reader, writer) = tokio::io::split(stream);
        let transport = ClientStream::prepare(reader, writer, StreamOptions::default())
            .start()
            .unwrap();
        let disconnect = transport.driver().await_disconnect();

        assert!(
            tokio::time::timeout(SETTLE_DELAY, transport.driver().await_disconnect())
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
            transport.driver().await_disconnect(),
        )
        .await
        .expect("a later wait completes at once");
    });
}

#[test]
fn should_carry_the_channels_of_two_protocols_over_one_stream() {
    LocalRuntime::run(async {
        let (near, far) = StreamFixture::create_transports();
        let user = duplex_client::Client::<calculator_client::User, _>::new(
            &near,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let member = duplex_client::Client::<login_client::Member, _>::new(
            &near,
            ChannelOptions::without_health_checks(),
        )
        .open(&Directory::create_credentials())
        .expect("the login channel writes its handshake credentials");
        let mut calculator = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            &far,
            ChannelOptions::without_health_checks(),
        );

        Adder.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();

        let mut service = duplex_provider::Provider::<login_provider::Service, _>::new(
            &far,
            ChannelOptions::without_health_checks(),
        );

        Directory.attach(&mut service);

        let _service = service.listen().unwrap();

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
                duplex_client::ClientState::Active(active) => {
                    active.ack().map(|ack| ack.greeting.clone())
                }
                _ => None,
            },
            Some("hello, ada".to_owned())
        );
    });
}

#[test]
fn should_reject_messages_while_a_peer_that_stopped_reading_holds_the_buffer_limit() {
    LocalRuntime::run(async {
        let stopped = Rc::new(Cell::new(false));
        let (user, _calculator) = StreamFixture::create_pair(Some(stopped.clone()));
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
        assert!(user.queued_bytes() <= 18 << 20);
    });
}

#[test]
fn should_take_messages_past_the_buffer_limit_while_the_peer_reads_them() {
    LocalRuntime::run(async {
        let (user, _calculator) = StreamFixture::create_pair(None);
        let log = calculator_client::Log {
            text: Cow::Owned("x".repeat(1 << 20)),
        };

        let mut most_queued_bytes = 0;

        for _ in 0..24 {
            assert_eq!(user.send(&log), Ok(()));
            tokio::task::yield_now().await;
            most_queued_bytes = most_queued_bytes.max(user.queued_bytes());

            while user.queued_bytes() > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }

        assert!(most_queued_bytes > 0);
        assert_eq!(user.queued_bytes(), 0);
    });
}

#[test]
fn should_hold_no_queued_bytes_after_a_failed_write() {
    LocalRuntime::run(async {
        let (reader, _peer) = tokio::io::duplex(STREAM_BYTES);
        let writer = BreakableWriter {
            broken: Rc::new(Cell::new(false)),
            waker: Rc::default(),
            accept_writes: false,
        };
        let (broken, waker) = (Rc::clone(&writer.broken), Rc::clone(&writer.waker));
        let options = duplex_transport::TransportOptions::new()
            .with_metrics()
            .with_logger(LogLevel::Warning, 2)
            .unwrap();
        let transport = ClientStream::prepare(reader, writer, options)
            .start()
            .unwrap();
        let user = duplex_client::Client::<calculator_client::User, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let log = calculator_client::Log {
            text: Cow::Borrowed("x"),
        };

        for _ in 0..3 {
            assert_eq!(user.send(&log), Ok(()));
            tokio::time::sleep(SETTLE_DELAY).await;
        }

        let stalled_bytes = user.queued_bytes();

        broken.set(true);
        if let Some(waker) = waker.borrow_mut().take() {
            waker.wake();
        }

        tokio::time::timeout(DEADLINE, transport.driver().await_disconnect())
            .await
            .unwrap();

        assert!(stalled_bytes > 0);
        assert_eq!(user.queued_bytes(), 0);

        let end = transport.end_details().unwrap();

        assert_eq!(end.failure, Some(duplex_transport::FailureCategory::Write));

        let sample = transport.metrics().unwrap().read();

        assert_eq!(sample.submission_failures, Some(1));
        assert_eq!(sample.records_completed, Some(0));
        assert!(sample.gauges.unwrap().submission_pending);
        assert_eq!(
            transport.take_log_reader().unwrap().end_details(),
            Some(end)
        );
    });
}

#[test]
fn should_count_the_record_until_the_final_flush_after_short_writes() {
    LocalRuntime::run(async {
        let (reader, _peer) = tokio::io::duplex(STREAM_BYTES);
        let writer = BreakableWriter {
            broken: Rc::new(Cell::new(false)),
            waker: Rc::default(),
            accept_writes: true,
        };
        let (broken, waker) = (Rc::clone(&writer.broken), Rc::clone(&writer.waker));
        let owner = ClientStream::prepare(reader, writer, StreamOptions::default());
        let _user = duplex_client::Client::<calculator_client::User, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let transport = owner.start().unwrap();

        tokio::time::timeout(Duration::from_secs(5), async {
            while waker.borrow().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the handshake record reaches flush");
        assert!(
            tokio::time::timeout(SETTLE_DELAY, transport.drain())
                .await
                .is_err()
        );
        assert!(transport.driver().queued_bytes() > 0);
        broken.set(true);

        let wake = waker.take().unwrap();

        wake.wake();
        tokio::time::timeout(
            Duration::from_secs(5),
            transport.driver().await_disconnect(),
        )
        .await
        .unwrap();
        assert_eq!(transport.driver().queued_bytes(), 0);
        assert_eq!(
            transport.end_details().unwrap().failure,
            Some(duplex_transport::FailureCategory::Flush)
        );
    });
}
