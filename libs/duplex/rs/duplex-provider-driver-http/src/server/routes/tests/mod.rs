#[path = "support/mod.rs"]
mod support;

use std::pin::pin;
use std::time::Duration;

use duplex_test_support::future::Executor;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::Driver;
use http_body_util::BodyExt;
use hyper::StatusCode;
use support::RouteFixture;
use tokio::io::AsyncWriteExt;

use crate::test_support::CalculatorFixture;
use crate::{ByteStream, EventStream, LongPoll};

#[test]
fn should_pause_between_records_in_one_post() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<ByteStream>::new();
        let gate = fixture.client.read_gate.clone();
        let received = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = received.clone();

        fixture.client.connect(
            Box::new(move |_| {
                count.update(|n| n + 1);
                if count.get() == 1 {
                    gate.pause();
                }
            }),
            Box::new(|| {}),
            Box::new(|| {}),
        );

        let mut post = pin!(
            fixture
                .server
                .post_batches(&fixture.client, &[1, 10, 1, 11], 0)
        );

        assert!(Executor::poll(&mut post).is_pending());
        assert_eq!(received.get(), 1);
        fixture.client.read_gate.resume();
        assert_eq!(post.await.status(), StatusCode::NO_CONTENT);
        assert_eq!(received.get(), 2);
    });
}

#[test]
fn should_reject_a_cursor_past_the_last_sequence_without_releasing_retained_bytes() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        assert!(fixture.client.send(&[42; 18]));

        let first = fixture.server.poll(fixture.request(0)).await;

        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(fixture.transport.driver().queued_bytes(), 0);

        let invalid = fixture.server.poll(fixture.request(u64::MAX)).await;

        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

        let replay = fixture.server.poll(fixture.request(0)).await;

        assert_eq!(
            replay.into_body().collect().await.unwrap().to_bytes(),
            first.into_body().collect().await.unwrap().to_bytes()
        );
        assert!(!fixture.client.send(&[43]));
        assert_eq!(fixture.client.backlog().last_sequence(), 1);
    });
}

#[test]
fn should_reuse_retention_capacity_only_after_the_peer_acknowledges() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        assert!(fixture.client.send(&[42; 18]));

        let _ = fixture.server.poll(fixture.request(0)).await;

        assert_eq!(fixture.transport.driver().queued_bytes(), 0);

        let mut poll_request = pin!(fixture.server.poll(fixture.request(1)));

        assert!(Executor::poll(&mut poll_request).is_pending());
        assert!(fixture.client.send(&[43; 18]));
        assert_eq!(fixture.transport.driver().queued_bytes(), 20);

        let bytes = poll_request
            .await
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes();

        assert_eq!(&bytes[..2], &[19, 2]);
        assert_eq!(&bytes[2..], &[43; 18]);
    });
}

#[test]
fn should_report_a_reply_overload_to_the_post_and_channel() {
    use duplex_channel::ChannelOptions;
    use duplex_core::ErrorCode;
    use duplex_provider::Provider;
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use typecast_binary::LengthEnvelope;
    use typecast_stream::{OutboundRecord, RecordStream};

    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();
        let channel = Provider::<Calculator, _>::new(
            &fixture.transport,
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        tokio::time::timeout(Duration::from_secs(1), async {
            while fixture.client.backlog().last_sequence() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        let mut batch = OutboundRecord::from(CalculatorFixture::open_request());

        RecordStream::<LengthEnvelope>::enclose(&mut batch);

        let status = fixture.post(batch.as_slice()).await;

        assert_eq!(channel.close_reason(), Some(ErrorCode::Overload));
        assert_eq!(fixture.client.backlog().last_sequence(), 1);
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    });
}

#[test]
fn should_reject_polls_before_the_next_sweep() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        fixture.overload();
        for _ in 0..2 {
            let response = fixture.server.poll(fixture.request(0)).await;

            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        }
    });
}

#[test]
fn should_fail_a_poll_waiting_at_overload() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();
        let mut request = pin!(fixture.server.poll(fixture.request(0)));

        assert!(Executor::poll(&mut request).is_pending());
        fixture.overload();

        let response = tokio::time::timeout(Duration::from_secs(1), request)
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    });
}

#[test]
fn should_deliver_poll_records_while_a_post_waits_for_reads_to_resume() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();
        let mut poll = pin!(fixture.server.poll(fixture.request(0)));

        assert!(Executor::poll(&mut poll).is_pending());
        fixture.transport.driver().pause();

        let mut post = pin!(fixture.server.post_batches(&fixture.client, &[1, 42], 0));

        assert!(Executor::poll(&mut post).is_pending());
        assert!(fixture.client.send(&[43; 18]));

        assert!(Executor::poll(&mut poll).is_ready());
        assert!(Executor::poll(&mut post).is_pending());
        assert_eq!(fixture.transport.driver().queued_bytes(), 0);
    });
}

#[test]
fn should_release_a_poll_for_a_post_acknowledgement_at_most_once_per_interval() {
    LocalRuntime::run(async {
        tokio::time::pause();

        let fixture = RouteFixture::<LongPoll>::new();
        let mut poll = pin!(fixture.server.poll(fixture.request(0)));
        let interval = Duration::from_millis(100);

        assert!(Executor::poll(&mut poll).is_pending());
        assert!(fixture.client.send(&[42]));
        assert_eq!(
            fixture
                .server
                .post_batches(&fixture.client, &[1, 43], 0)
                .await
                .status(),
            StatusCode::OK
        );

        let start = tokio::time::Instant::now();

        assert_eq!(poll.await.status(), StatusCode::NO_CONTENT);
        assert!((interval..interval * 2).contains(&start.elapsed()));

        let next_start = tokio::time::Instant::now();

        assert_eq!(
            fixture.server.poll(fixture.request(0)).await.status(),
            StatusCode::NO_CONTENT
        );
        assert!((interval..interval * 2).contains(&next_start.elapsed()));

        let mut next = pin!(fixture.server.poll(fixture.request(1)));

        assert!(Executor::poll(&mut next).is_pending());
        tokio::time::advance(interval * 2).await;
        assert!(Executor::poll(&mut next).is_pending());
        assert!(fixture.client.send(&[44]));
        assert_eq!(next.await.status(), StatusCode::OK);
    });
}

#[test]
fn should_accept_an_empty_acknowledgement_post_while_reads_are_paused() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<EventStream>::new();

        fixture.transport.driver().pause();
        assert!(fixture.client.send(&[42; 18]));

        let output = fixture.start_post(0, 1).await;

        assert_eq!(
            RouteFixture::<EventStream>::read_status(output).await,
            StatusCode::NO_CONTENT
        );
        assert!(!fixture.transport.driver().notifies_capacity());
    });
}

#[test]
fn should_end_an_idle_stream_when_a_paused_post_blocks_acknowledgement() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<ByteStream>::new();
        let driver = fixture.transport.driver();
        let mut stream = fixture.server.serve_stream(fixture.request(0)).into_body();

        assert!(fixture.client.send(&[42; 18]));
        assert!(stream.frame().await.unwrap().is_ok());
        assert_eq!(driver.record_capacity().unwrap().available, 0);
        driver.pause();

        let mut post = pin!(fixture.server.post_batches(&fixture.client, &[1, 42], 0));

        assert!(Executor::poll(&mut post).is_pending());
        assert!(
            tokio::time::timeout(Duration::from_secs(1), stream.frame())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(driver.record_capacity().unwrap().available, 0);

        let mut next = fixture.server.serve_stream(fixture.request(1)).into_body();

        assert!(fixture.client.send(&[43; 18]));

        let frame = next.frame().await.unwrap().unwrap().into_data().unwrap();

        assert_eq!(&frame[..2], &[19, 2]);
        assert_eq!(&frame[2..], &[43; 18]);
        assert!(Executor::poll(&mut post).is_pending());
        driver.resume();
        assert_eq!(post.await.status(), StatusCode::NO_CONTENT);
    });
}

#[test]
fn should_reject_event_stream_reconnection_after_overload() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<EventStream>::new();
        let mut stream = fixture.server.serve_events(fixture.request(0)).into_body();

        assert!(stream.frame().await.is_some());
        fixture.overload();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), stream.frame())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            fixture.server.serve_events(fixture.request(0)).status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    });
}

#[test]
fn should_reject_byte_stream_reconnection_after_overload() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<ByteStream>::new();
        let mut stream = fixture.server.serve_stream(fixture.request(0)).into_body();

        tokio::task::yield_now().await;
        fixture.overload();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), stream.frame())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            fixture.server.serve_stream(fixture.request(0)).status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    });
}

#[test]
fn should_reject_a_post_before_reading_its_body_after_overload() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        fixture.overload();

        let output = fixture.start_post(2, 0).await;

        assert_eq!(
            RouteFixture::<LongPoll>::read_status(output).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
    });
}

#[test]
fn should_reject_a_post_if_overload_occurs_during_body_collection() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<ByteStream>::new();

        assert!(fixture.client.send(&[1]));

        let mut output = fixture.start_post(2, 1).await;

        output.write_all(&[1]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while fixture.transport.driver().queued_bytes() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        fixture.overload();
        output.write_all(&[42]).await.unwrap();
        assert_eq!(
            RouteFixture::<ByteStream>::read_status(output).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
    });
}

#[test]
fn should_reject_a_post_waiting_for_reads_to_resume() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();
        let count = fixture.overload_on_receive(1);

        fixture.client.read_gate.pause();

        let mut post = pin!(fixture.server.post_batches(&fixture.client, &[1, 42], 0));

        assert!(Executor::poll(&mut post).is_pending());
        fixture.overload();

        let response = tokio::time::timeout(Duration::from_secs(1), post)
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(count.get(), 0);
    });
}

#[test]
fn should_reject_a_post_on_the_first_or_a_later_batch_failure() {
    LocalRuntime::run(async {
        for index in 1..=3 {
            let fixture = RouteFixture::<EventStream>::new();
            let count = fixture.overload_on_receive(index);
            let status = fixture.post(&[1, 10, 1, 11, 1, 12]).await;

            assert_eq!(count.get(), index);
            assert_eq!(fixture.transport.driver().queued_bytes(), 0);
            assert_eq!(fixture.client.backlog().last_sequence(), 0);
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        }
    });
}

#[test]
fn should_distinguish_malformed_input_from_a_prior_reply_failure() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<EventStream>::new();
        let count = fixture.overload_on_receive(1);

        assert_eq!(fixture.post(&[2, 42]).await, StatusCode::BAD_REQUEST);
        assert_eq!(count.get(), 0);
        assert_eq!(
            fixture.post(&[1, 42, 2, 42]).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(count.get(), 1);
    });
}

#[test]
fn should_reject_a_stream_when_acknowledgement_resumes_an_oversized_write() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<ByteStream>::new();

        fixture.overload_on_progress();

        let response = fixture.server.serve_stream(fixture.request(1));

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    });
}

#[test]
fn should_fail_a_poll_when_handoff_resumes_an_oversized_write() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        fixture.overload_on_progress();

        let response = fixture.server.poll(fixture.request(0)).await;

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    });
}

#[test]
fn should_fail_a_post_when_handoff_resumes_an_oversized_write() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();

        fixture.overload_on_progress();
        assert_eq!(
            fixture.post(&[1, 42]).await,
            StatusCode::SERVICE_UNAVAILABLE
        );
    });
}

#[test]
fn should_deliver_batches_and_replay_a_lost_poll_response() {
    LocalRuntime::run(async {
        let fixture = RouteFixture::<LongPoll>::new();
        let count = fixture.overload_on_receive(3);

        assert_eq!(fixture.post(&[1, 10, 1, 11]).await, StatusCode::NO_CONTENT);
        assert_eq!(count.get(), 2);
        assert!(fixture.client.send(&[42]));
        for _ in 0..2 {
            let response = fixture.server.poll(fixture.request(0)).await;

            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                &response.into_body().collect().await.unwrap().to_bytes()[..],
                &[2, 1, 42]
            );
            assert_eq!(fixture.transport.driver().queued_bytes(), 0);
        }
    });
}
