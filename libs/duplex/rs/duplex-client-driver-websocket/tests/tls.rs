use duplex_channel::ChannelOptions;
use duplex_client_driver_websocket::{ClientOptions, ConnectError, WebSocketConnector};
use duplex_provider_driver_websocket::{ProviderConnection, ProviderOptions};
use duplex_test_support::fixtures::{calculator_client, calculator_provider};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::TransportOptions;
#[cfg(feature = "security")]
use duplex_transport::{Security, SecurityRole};

use crate::support::tls::{TestCertificateAuthority, TestTlsWebSocketServer};

#[test]
fn should_connect_over_wss_with_trusted_ca_and_matching_hostname() {
    LocalRuntime::run(async {
        let ca = TestCertificateAuthority::generate();
        let identity = ca.issue_server(vec!["127.0.0.1".to_owned(), "localhost".to_owned()]);
        let server = TestTlsWebSocketServer::accept_one(identity, ProviderOptions::default()).await;
        let url = format!("wss://127.0.0.1:{}/duplex", server.local_addr().port());
        let client_options = ClientOptions::default().with_tls(ca.client_config());

        let (client_prepared, server_connection) = tokio::join!(
            WebSocketConnector::prepare(&url, &client_options, TransportOptions::default()),
            server.finish(),
        );
        let client_prepared = client_prepared.expect("trusted wss:// connection should succeed");
        let server_prepared = ProviderConnection::adopt_connection(
            server_connection.expect("server TLS WebSocket accept"),
            TransportOptions::default(),
        );

        let client = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let provider = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            server_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        provider.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b);
        });

        let _client_transport = client_prepared.start().unwrap();
        let _server_transport = server_prepared.start().unwrap();

        let sum = client
            .send(&calculator_client::Add { a: 30, b: 12 })
            .unwrap()
            .await
            .unwrap();

        assert_eq!(sum, 42);
    });
}

#[test]
fn should_reject_untrusted_certificate_over_wss() {
    LocalRuntime::run(async {
        let server_ca = TestCertificateAuthority::generate();
        let other_ca = TestCertificateAuthority::generate();
        let identity = server_ca.issue_server(vec!["127.0.0.1".to_owned()]);
        let server = TestTlsWebSocketServer::accept_one(identity, ProviderOptions::default()).await;
        let url = format!("wss://127.0.0.1:{}/duplex", server.local_addr().port());

        // Client trusts a different CA, so certificate validation must fail.
        let client_options = ClientOptions::default().with_tls(other_ca.client_config());
        let (result, server_conn) = tokio::join!(
            WebSocketConnector::connect(&url, &client_options),
            server.finish(),
        );

        assert!(matches!(result, Err(ConnectError::Tls(_))));
        assert!(server_conn.is_none());

        // Default root store (webpki-roots) must also reject self-signed loopback certs.
        let identity2 = server_ca.issue_server(vec!["127.0.0.1".to_owned()]);
        let server2 =
            TestTlsWebSocketServer::accept_one(identity2, ProviderOptions::default()).await;
        let url2 = format!("wss://127.0.0.1:{}/duplex", server2.local_addr().port());
        let default_options = ClientOptions::default();
        let (result2, server_conn2) = tokio::join!(
            WebSocketConnector::connect(&url2, &default_options),
            server2.finish(),
        );

        assert!(matches!(result2, Err(ConnectError::Tls(_))));
        assert!(server_conn2.is_none());
    });
}

#[test]
fn should_reject_hostname_mismatch_over_wss() {
    LocalRuntime::run(async {
        let ca = TestCertificateAuthority::generate();
        let identity = ca.issue_server(vec!["other.example.test".to_owned()]);
        let server = TestTlsWebSocketServer::accept_one(identity, ProviderOptions::default()).await;
        let url = format!("wss://127.0.0.1:{}/duplex", server.local_addr().port());
        let client_options = ClientOptions::default().with_tls(ca.client_config());

        let (result, server_conn) = tokio::join!(
            WebSocketConnector::connect(&url, &client_options),
            server.finish(),
        );

        assert!(matches!(result, Err(ConnectError::Tls(_))));
        assert!(server_conn.is_none());
    });
}

#[cfg(feature = "security")]
#[test]
fn should_layer_duplex_noise_security_independently_over_wss() {
    LocalRuntime::run(async {
        let ca = TestCertificateAuthority::generate();
        let identity = ca.issue_server(vec!["127.0.0.1".to_owned()]);
        let server = TestTlsWebSocketServer::accept_one(identity, ProviderOptions::default()).await;
        let url = format!("wss://127.0.0.1:{}/duplex", server.local_addr().port());
        let client_options = ClientOptions::default().with_tls(ca.client_config());

        let client_identity = [3u8; 32];
        let server_identity = [4u8; 32];
        let client_security = Security::new(SecurityRole::Initiator)
            .with_identity(client_identity)
            .with_pinned_keys(vec![Security::derive_public_key(server_identity)]);
        let server_security = Security::new(SecurityRole::Responder)
            .with_identity(server_identity)
            .with_pinned_keys(vec![Security::derive_public_key(client_identity)]);

        let (client_prepared, server_connection) = tokio::join!(
            WebSocketConnector::prepare_with_security(
                &url,
                &client_options,
                client_security,
                TransportOptions::default(),
            ),
            server.finish(),
        );
        let client_prepared = client_prepared.expect("wss:// + Noise client prepare");
        let server_prepared = ProviderConnection::adopt_connection_with_security(
            server_connection.expect("wss:// server accept"),
            server_security,
            TransportOptions::default(),
        );

        let client = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let provider = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            server_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        provider.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b);
        });

        let _client_transport = client_prepared.start().unwrap();
        let _server_transport = server_prepared.start().unwrap();

        let sum = client
            .send(&calculator_client::Add { a: 100, b: 23 })
            .unwrap()
            .await
            .unwrap();

        assert_eq!(sum, 123);
    });
}
