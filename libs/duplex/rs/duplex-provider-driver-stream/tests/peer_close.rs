use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_test_support::Recorder;
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Confirm, Log};
use duplex_test_support::frames::Frame;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::Error;
use tokio::io::AsyncWriteExt;

use crate::support::peer_close::PeerCloseFixture;

#[test]
fn should_deliver_a_peer_close_blocked_by_a_sibling_fragment_at_end_of_stream() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;
        let confirmation = fixture
            .calculator
            .send(&Confirm {
                question: "received?".into(),
            })
            .unwrap();

        fixture.send_tracker_fragment().await;
        fixture
            .send_calculator(vec![
                PeerCloseFixture::create_log("log"),
                Frame::ResponseEnd {
                    id: 0,
                    body: BinaryCodec::encode_bytes(&true),
                },
                PeerCloseFixture::create_close(),
                PeerCloseFixture::create_log("late"),
            ])
            .await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(
            *fixture.events.borrow(),
            ["log", "Denial", "ConnectionLoss"]
        );
        assert_eq!(confirmation.await, Ok(true));
        assert_eq!(
            fixture.tracker.close_reason(),
            Some(ErrorCode::ConnectionLoss)
        );
    });
}

#[test]
fn should_deliver_a_peer_close_over_several_dispatch_cycles_at_end_of_stream() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;
        let mut frames = PeerCloseFixture::create_logs(3000);
        let mut expected_events = (0..3000).map(|index| index.to_string()).collect::<Vec<_>>();

        frames.push(PeerCloseFixture::create_close());
        expected_events.extend(["Denial".to_owned(), "ConnectionLoss".to_owned()]);
        fixture.send_calculator(frames).await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(*fixture.events.borrow(), expected_events);
    });
}

#[test]
fn should_discard_a_blocked_peer_close_when_the_last_record_is_truncated() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;

        fixture.send_tracker_fragment().await;
        fixture
            .send_calculator(vec![
                PeerCloseFixture::create_log("log"),
                PeerCloseFixture::create_close(),
            ])
            .await;
        fixture.send_partial_record().await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(*fixture.events.borrow(), ["ConnectionLoss"]);
    });
}

#[test]
fn should_discard_deliveries_without_a_peer_close_at_end_of_stream() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;

        fixture.send_tracker_fragment().await;
        fixture
            .send_calculator(vec![PeerCloseFixture::create_log("log")])
            .await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(*fixture.events.borrow(), ["ConnectionLoss"]);
    });
}

#[test]
fn should_refuse_new_messages_while_a_peer_close_waits_after_end_of_stream() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;
        let calculator = fixture.calculator.clone();
        let (refusals, record_refusal) = Recorder::create();

        fixture.calculator.subscribe::<Log>(move |_, _| {
            record_refusal(
                calculator
                    .send(&Confirm {
                        question: "late?".into(),
                    })
                    .err(),
            );
        });
        fixture.send_tracker_fragment().await;
        fixture
            .send_calculator(vec![
                PeerCloseFixture::create_log("log"),
                PeerCloseFixture::create_close(),
            ])
            .await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(
            *refusals.borrow(),
            [Some(Error::ChannelEnd(ErrorCode::Denial))]
        );
    });
}

#[test]
fn should_finish_a_peer_close_when_a_write_fails_after_end_of_stream() {
    LocalRuntime::run(async {
        let mut fixture = PeerCloseFixture::connect().await;
        let _confirmation = fixture
            .calculator
            .send(&Confirm {
                question: "x".repeat(10_000).into(),
            })
            .unwrap();
        let output = Rc::clone(&fixture.output);
        let transport = fixture.transport.clone();
        let (end_reasons, record_end_reason) = Recorder::create();

        fixture.calculator.subscribe::<Log>(move |log, _| {
            if log.text == "1500" {
                record_end_reason(transport.end_reason());
                output.take();
            }
        });

        let mut frames = PeerCloseFixture::create_logs(3000);

        frames.push(PeerCloseFixture::create_close());
        fixture.send_calculator(frames).await;
        fixture.peer.shutdown().await.unwrap();
        fixture.wait_for_disconnect().await;

        assert_eq!(*end_reasons.borrow(), [Some(ErrorCode::ConnectionLoss)]);
        assert_eq!(fixture.events.borrow().len(), 3002);
    });
}
