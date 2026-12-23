use duplex_core::{Channel, ChannelOptions, Driver, ErrorCode};
use duplex_driver_websocket::{WebSocketOptions, WebSocketServer};
use duplex_test_support::fixtures::calculator_provider;
use duplex_test_support::local::run_local;
use futures_util::StreamExt;
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::support::server::{connect, extract_refusal_status};

#[test]
fn should_count_outstanding_batches_until_flushed() {
    run_local(async {
        let mut server = WebSocketServer::bind("127.0.0.1:0", WebSocketOptions::default())
            .await
            .expect("server binds");
        let mut client = connect(server.local_addr(), "/duplex", None)
            .await
            .expect("connects");
        let transport = server.accept().await.expect("accepts");
        let driver = transport.driver();
        driver.send(vec![1, 2].into());
        driver.send(vec![3].into());
        assert_eq!(driver.queued_bytes(), 3);
        for expected in [vec![1, 2], vec![3]] {
            let message = client.next().await.expect("a message").expect("receives");
            assert_eq!(message.into_data(), expected);
        }
        assert_eq!(driver.queued_bytes(), 0);
    });
}

#[test]
fn should_refuse_pages_of_origins_it_does_not_allow_and_other_paths() {
    run_local(async {
        let options = WebSocketOptions {
            allow_origin: Some("http://pages.test".to_owned()),
            ..WebSocketOptions::default()
        };
        let server = WebSocketServer::bind("127.0.0.1:0", options)
            .await
            .expect("the websocket server binds to a local port");
        let other_path_status =
            extract_refusal_status(connect(server.local_addr(), "/other", None).await);
        let other_origin_status = extract_refusal_status(
            connect(server.local_addr(), "/duplex", Some("http://evil.test")).await,
        );
        let allowed_connection =
            connect(server.local_addr(), "/duplex", Some("http://pages.test")).await;

        assert_eq!(other_path_status, Some(StatusCode::NOT_FOUND));
        assert_eq!(other_origin_status, Some(StatusCode::FORBIDDEN));
        assert!(allowed_connection.is_ok());
    });
}

#[test]
fn should_give_the_hub_of_each_client_until_it_goes() {
    run_local(async {
        let mut server = WebSocketServer::bind("127.0.0.1:0", WebSocketOptions::default())
            .await
            .expect("the websocket server binds to a local port");
        let client = connect(server.local_addr(), "/duplex", None)
            .await
            .expect("the websocket handshake succeeds");
        let transport = server
            .accept()
            .await
            .expect("the server accepts the client transport");
        let channel = Channel::<calculator_provider::Calculator, _>::new(
            &transport,
            ChannelOptions::without_health_checks(),
        );

        drop(client);

        let reason = channel.close_event().await;

        assert_eq!(reason, ErrorCode::ConnectionLoss);
    });
}
