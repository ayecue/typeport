use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_provider_driver_websocket::{
    OriginPolicy, ProviderOptions, ProviderWebSocketDriver, WebSocketListener,
};
use duplex_test_support::fixtures::calculator_provider;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Submission};
use futures_util::{SinkExt, StreamExt};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::support::client::{DEADLINE, RawWebSocketClient};

#[test]
fn should_expose_provider_only_persistent_capabilities() {
    assert_eq!(
        ProviderWebSocketDriver::CAPABILITIES,
        Capabilities::PROVIDER.with(Capabilities::PERSISTENT)
    );
    assert!(
        ProviderWebSocketDriver::CAPABILITIES.supports(Role::Provider, Capabilities::PERSISTENT)
    );
    assert!(!ProviderWebSocketDriver::CAPABILITIES.supports(Role::Client, Capabilities::NONE));
}

#[test]
fn should_count_outstanding_batches_until_flushed() {
    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .expect("WebSocket bind failed");
        let mut client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .expect("WebSocket handshake failed");
        let prepared = server.accept().await.expect("WebSocket accept failed");
        let transport = prepared.start().expect("WebSocket start failed");
        let driver = transport.driver();

        assert!(matches!(
            driver.submit(vec![1, 2].into(), 1),
            Submission::Pending
        ));
        assert_eq!(driver.queued_bytes(), 2);
        assert!(!driver.is_writable());
        while !driver.is_writable() {
            tokio::task::yield_now().await;
        }

        assert!(driver.is_writable());
        assert!(matches!(
            driver.submit(vec![3].into(), 2),
            Submission::Pending
        ));
        for expected in [vec![1, 2], vec![3]] {
            let message = client
                .next()
                .await
                .expect("unexpected EOF")
                .expect("WebSocket read failed");

            assert_eq!(message.into_data(), expected);
        }

        assert_eq!(driver.queued_bytes(), 0);
    });
}

#[test]
fn should_reject_invalid_origins_and_paths() {
    LocalRuntime::run(async {
        let options = ProviderOptions::default()
            .with_origin(OriginPolicy::Exact("http://pages.test".to_owned()));
        let server = WebSocketListener::bind("127.0.0.1:0", options)
            .await
            .expect("WebSocket bind failed");
        let other_path_status = RawWebSocketClient::refusal_status(
            RawWebSocketClient::connect(server.local_addr(), "/other", None).await,
        );
        let other_origin_status = RawWebSocketClient::refusal_status(
            RawWebSocketClient::connect(server.local_addr(), "/duplex", Some("http://evil.test"))
                .await,
        );
        let allowed_connection =
            RawWebSocketClient::connect(server.local_addr(), "/duplex", Some("http://pages.test"))
                .await;

        assert_eq!(other_path_status, Some(StatusCode::NOT_FOUND));
        assert_eq!(other_origin_status, Some(StatusCode::FORBIDDEN));
        assert!(allowed_connection.is_ok());
    });
}

#[test]
fn should_close_channels_on_client_disconnect() {
    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .expect("WebSocket bind failed");
        let client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .expect("WebSocket handshake failed");
        let prepared = server.accept().await.expect("WebSocket accept failed");
        let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let _transport = prepared.start().unwrap();

        drop(client);

        assert_eq!(channel.close_event().await, ErrorCode::ConnectionLoss);
    });
}

#[test]
fn should_report_a_peer_close_without_a_read_failure() {
    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .unwrap();
        let mut client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .unwrap();
        let prepared = server.accept().await.unwrap();
        let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = prepared.start().unwrap();

        assert!(client.next().await.unwrap().unwrap().is_binary());
        client.close(None).await.unwrap();

        assert_eq!(channel.close_event().await, ErrorCode::ConnectionLoss);
        assert_eq!(transport.end_details().unwrap().failure, None);
    });
}

#[test]
fn should_use_an_upgraded_websocket() {
    LocalRuntime::run(async {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("TCP bind failed");
        let address = listener.local_addr().expect("missing listener address");
        let (client, prepared) = tokio::join!(
            RawWebSocketClient::connect(address, "/any", None),
            RawWebSocketClient::accept_upgraded(&listener)
        );
        let mut client = client.expect("WebSocket handshake failed");
        let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = prepared.start().unwrap();
        let first_message = client
            .next()
            .await
            .expect("unexpected EOF")
            .expect("WebSocket read failed");

        client
            .send(Message::Binary(first_message.clone().into_data()))
            .await
            .expect("WebSocket write failed");
        client.close(None).await.expect("WebSocket close failed");

        assert!(first_message.is_binary());
        assert_eq!(channel.close_event().await, ErrorCode::ConnectionLoss);
        assert_eq!(transport.end_details().unwrap().failure, None);
    });
}

#[test]
fn should_enforce_max_connections_and_release_permits_on_disconnect() {
    LocalRuntime::run(async {
        let options = ProviderOptions::default().with_max_connections(1);
        let mut server = WebSocketListener::bind("127.0.0.1:0", options)
            .await
            .unwrap();
        let mut first_client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .unwrap();
        let first_prepared = server.accept().await.unwrap();

        let refused_status = RawWebSocketClient::refusal_status(
            RawWebSocketClient::connect(server.local_addr(), "/duplex", None).await,
        );

        assert_eq!(refused_status, Some(StatusCode::SERVICE_UNAVAILABLE));

        // Dropping unstarted prepared transport releases the connection permit.
        drop(first_prepared);

        let _ = first_client.next().await;

        tokio::time::sleep(Duration::from_millis(20)).await;

        let second_client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .expect("permit should be available after previous connection ended");
        let second_prepared = server.accept().await.unwrap();
        let _transport = second_prepared.start().unwrap();

        drop(second_client);
    });
}

#[test]
fn should_keep_the_permit_until_the_socket_closes() {
    LocalRuntime::run(async {
        let options = ProviderOptions::default().with_max_connections(1);
        let mut server = WebSocketListener::bind("127.0.0.1:0", options)
            .await
            .unwrap();
        let address = server.local_addr();
        let mut client = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();
        let transport = server.accept().await.unwrap().start().unwrap();
        let retained = transport.clone();

        transport
            .downgrade()
            .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
        assert!(matches!(client.next().await, Some(Ok(Message::Close(_)))));
        timeout(DEADLINE, async {
            while RawWebSocketClient::connect(address, "/duplex", None)
                .await
                .is_err()
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("a retained handle must not keep the permit");
        drop(retained);
    });
}

#[test]
fn should_cancel_unfinished_upgrades_when_the_listener_drops() {
    LocalRuntime::run(async {
        let server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .unwrap();
        let mut stalled = TcpStream::connect(server.local_addr()).await.unwrap();

        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(server);

        assert_eq!(
            timeout(DEADLINE, stalled.read(&mut [0]))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    });
}
