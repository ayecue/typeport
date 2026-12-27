use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, FailureCategory, Submission, TransportEnd, TransportOptions};
use duplex_transport_websocket::{MessageLimits, WebSocketConnection};
use futures_util::{StreamExt, stream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use crate::support::roles::TestProviderRole;
use crate::support::sink::GatedSink;
use crate::support::socket::{DEADLINE, SMALL_PIPE_BYTES, SocketFixture};

#[test]
fn should_distinguish_an_orderly_close_from_a_lost_connection() {
    LocalRuntime::run(async {
        for (is_orderly, failure) in [(true, None), (false, Some(FailureCategory::Read))] {
            let limits = MessageLimits::default();
            let (socket, mut peer) = SocketFixture::create_pair(SMALL_PIPE_BYTES, limits).await;
            let transport = WebSocketConnection::from_stream(socket, limits)
                .prepare(TestProviderRole, TransportOptions::default())
                .start()
                .unwrap();

            if is_orderly {
                peer.close(None).await.unwrap();
            }

            drop(peer);
            timeout(DEADLINE, transport.driver().await_disconnect())
                .await
                .unwrap();
            assert_eq!(
                transport.end_details(),
                Some(TransportEnd {
                    reason: ErrorCode::ConnectionLoss,
                    failure,
                })
            );
        }
    });
}

#[test]
fn should_send_a_close_frame_after_the_last_batch() {
    LocalRuntime::run(async {
        let limits = MessageLimits::default();
        let (socket, mut peer) = SocketFixture::create_pair(SMALL_PIPE_BYTES, limits).await;
        let resource = Rc::new(());
        let transport = WebSocketConnection::from_stream(socket, limits)
            .with_resource(Rc::clone(&resource))
            .prepare(TestProviderRole, TransportOptions::default())
            .start()
            .unwrap();

        assert!(matches!(
            transport.driver().submit(vec![1, 2].into(), 1),
            Submission::Pending
        ));
        assert_eq!(
            peer.next().await.unwrap().unwrap(),
            Message::Binary(vec![1, 2].into())
        );
        assert_eq!(transport.driver().queued_bytes(), 0);
        assert_eq!(Rc::strong_count(&resource), 2);

        drop(transport);
        assert!(matches!(
            timeout(DEADLINE, peer.next()).await.unwrap(),
            Some(Ok(Message::Close(_)))
        ));
        timeout(DEADLINE, async {
            while Rc::strong_count(&resource) != 1 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the closed connection releases its resource");
    });
}

#[test]
fn should_abort_a_blocked_write_without_closing_in_the_middle_of_it() {
    LocalRuntime::run(async {
        let limits = MessageLimits::default();
        let (socket, mut peer) = SocketFixture::create_pair(SMALL_PIPE_BYTES, limits).await;
        let resource = Rc::new(());
        let transport = WebSocketConnection::from_stream(socket, limits)
            .with_resource(Rc::clone(&resource))
            .prepare(TestProviderRole, TransportOptions::default())
            .start()
            .unwrap();

        assert!(matches!(
            transport.driver().submit(vec![7; 64 * 1024].into(), 1),
            Submission::Pending
        ));
        tokio::task::yield_now().await;
        assert_eq!(transport.driver().queued_bytes(), 64 * 1024);
        drop(transport);
        while Rc::strong_count(&resource) != 1 {
            tokio::task::yield_now().await;
        }

        assert!(
            timeout(DEADLINE, peer.next())
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
    });
}

#[test]
fn should_release_the_socket_when_task_setup_panics_outside_a_local_set() {
    let resource = Rc::new(());
    let prepared = WebSocketConnection::from_parts::<()>(
        stream::pending(),
        GatedSink::default(),
        MessageLimits::default(),
    )
    .with_resource(Rc::clone(&resource))
    .prepare(TestProviderRole, TransportOptions::default());
    let retained = prepared.transport().clone();

    assert!(catch_unwind(AssertUnwindSafe(|| prepared.start())).is_err());
    assert_eq!(retained.end_reason(), Some(ErrorCode::ClosedChannel));
    assert_eq!(Rc::strong_count(&resource), 1);
}
