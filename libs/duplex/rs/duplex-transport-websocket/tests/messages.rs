use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Protocol, Role};
use duplex_provider::Provider;
use duplex_test_support::fixtures::calculator_provider::{Calculation, Calculator};
use duplex_test_support::frames::{CORE, Frame, Slice, Version};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{FailureCategory, TransportEnd, TransportOptions};
use duplex_transport_websocket::{MessageLimits, WebSocketConnection};
use futures_util::{SinkExt, StreamExt};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use crate::support::roles::TestProviderRole;
use crate::support::socket::{DEADLINE, LARGE_PIPE_BYTES, SocketFixture};

#[test]
fn should_reassemble_fragments_and_ignore_other_messages() {
    LocalRuntime::run(async {
        let limits = MessageLimits::default();
        let (socket, mut peer) = SocketFixture::create_pair(LARGE_PIPE_BYTES, limits).await;
        let prepared = WebSocketConnection::from_stream(socket, limits)
            .prepare(TestProviderRole, TransportOptions::default());
        let channel = Provider::<Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = prepared.start().unwrap();
        let batch = Slice {
            core: CORE,
            channel: Calculation::CHANNEL_ID,
            sender: Role::Client as u8,
            connection: 0,
            frames: vec![Frame::Open {
                id: 7,
                core: Version { major: 2, minor: 0 },
                protocol: Version { major: 1, minor: 1 },
                fingerprint: Calculation::VERSIONS[1].fingerprint,
                payload: Vec::new(),
            }],
        }
        .encode();

        peer.send(Message::Text("ignored".into())).await.unwrap();
        peer.send(SocketFixture::create_fragment(&batch[..2], true, false))
            .await
            .unwrap();
        peer.send(Message::Ping(b"between"[..].into()))
            .await
            .unwrap();
        peer.send(SocketFixture::create_fragment(&batch[2..5], false, false))
            .await
            .unwrap();
        assert!(channel.connection().is_none());
        peer.send(SocketFixture::create_fragment(&batch[5..], false, true))
            .await
            .unwrap();
        timeout(DEADLINE, async {
            while channel.connection().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the reassembled Open connects the channel");

        let mut has_pong = false;

        while !has_pong {
            let message = timeout(DEADLINE, peer.next()).await.unwrap().unwrap();

            has_pong = message.unwrap() == Message::Pong(b"between"[..].into());
        }

        assert_eq!(transport.end_details(), None);
    });
}

#[test]
fn should_reject_messages_beyond_the_limit() {
    LocalRuntime::run(async {
        let limits = MessageLimits::default().with_max_batch(8);

        for messages in [
            vec![Message::Binary(vec![0; 9].into())],
            vec![
                SocketFixture::create_fragment(&[0; 5], true, false),
                SocketFixture::create_fragment(&[0; 5], false, true),
            ],
        ] {
            let (socket, mut peer) = SocketFixture::create_pair(LARGE_PIPE_BYTES, limits).await;
            let transport = WebSocketConnection::from_stream(socket, limits)
                .prepare(TestProviderRole, TransportOptions::default())
                .start()
                .unwrap();

            for message in messages {
                peer.send(message).await.unwrap();
            }

            timeout(DEADLINE, transport.driver().await_disconnect())
                .await
                .unwrap();
            assert_eq!(
                transport.end_details(),
                Some(TransportEnd {
                    reason: ErrorCode::Overload,
                    failure: Some(FailureCategory::Framing),
                })
            );
        }
    });
}
