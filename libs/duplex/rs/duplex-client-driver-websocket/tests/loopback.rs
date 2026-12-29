use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client_driver_websocket::{
    ClientOptions, ClientWebSocketDriver, ConnectError, WebSocketConnector, WebSocketEndpoint,
};
use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_provider_driver_websocket::{OriginPolicy, ProviderOptions, WebSocketListener};
use duplex_test_support::fixtures::{calculator_client, calculator_provider};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, TransportOptions};
#[cfg(feature = "security")]
use duplex_transport::{Security, SecurityRole};
use tokio::net::TcpListener;

#[test]
fn should_expose_client_only_persistent_capabilities() {
    assert_eq!(
        ClientWebSocketDriver::CAPABILITIES,
        Capabilities::CLIENT.with(Capabilities::PERSISTENT)
    );
    assert!(ClientWebSocketDriver::CAPABILITIES.supports(Role::Client, Capabilities::PERSISTENT));
    assert!(!ClientWebSocketDriver::CAPABILITIES.supports(Role::Provider, Capabilities::NONE));
}

#[test]
fn should_validate_urls_and_headers_before_dialing() {
    assert!(matches!(
        WebSocketEndpoint::parse("http://127.0.0.1:8080/duplex"),
        Err(ConnectError::UnsupportedScheme(scheme)) if scheme == "http"
    ));
    assert!(matches!(
        WebSocketEndpoint::parse("https://example.test/duplex"),
        Err(ConnectError::UnsupportedScheme(scheme)) if scheme == "https"
    ));
    assert!(matches!(
        WebSocketEndpoint::parse("ws:///duplex"),
        Err(ConnectError::InvalidUrl(_))
    ));
    assert!(matches!(
        WebSocketEndpoint::parse("ws://127.0.0.1:notaport/duplex"),
        Err(ConnectError::InvalidUrl(_))
    ));
    assert!(matches!(
        WebSocketEndpoint::parse("ws://[::1]:8443/duplex"),
        Ok(endpoint) if endpoint.host() == "::1" && endpoint.port() == 8443 && !endpoint.is_tls()
    ));
    assert!(matches!(
        WebSocketEndpoint::parse("wss://example.test/duplex"),
        Ok(endpoint) if endpoint.host() == "example.test" && endpoint.port() == 443 && endpoint.is_tls()
    ));

    LocalRuntime::run(async {
        let options = ClientOptions::default().with_header("bad header name", "value");
        let result = WebSocketConnector::connect("ws://127.0.0.1:1/duplex", &options).await;

        assert!(matches!(result, Err(ConnectError::InvalidHeader { .. })));
    });
}

#[test]
fn should_exchange_requests_and_reverse_requests_over_loopback_ws() {
    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .unwrap();
        let url = format!("ws://{}/duplex", server.local_addr());

        let client_options = ClientOptions::default();
        let (client_prepared, server_prepared) = tokio::join!(
            WebSocketConnector::prepare(&url, &client_options, TransportOptions::default()),
            server.accept(),
        );
        let client_prepared = client_prepared.expect("client connect");
        let server_prepared = server_prepared.expect("server accept");

        // Attach handlers on both prepared transports BEFORE starting I/O.
        let client_builder = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        );

        client_builder
            .handle_ref::<calculator_client::Confirm>(|request, responder, _| {
                responder.respond(request.question == "add?");
            })
            .unwrap();

        let client_channel = client_builder.connect().unwrap();

        let provider_builder = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            server_prepared.transport(),
            ChannelOptions::without_health_checks(),
        );
        let provider_channel = Rc::new(provider_builder.listen().unwrap());
        let provider_ref = Rc::clone(&provider_channel);

        provider_channel.handle(move |request: calculator_provider::Add, responder, _| {
            let provider = Rc::clone(&provider_ref);

            tokio::task::spawn_local(async move {
                let confirmed = provider
                    .send(&calculator_provider::Confirm {
                        question: "add?".into(),
                    })
                    .unwrap()
                    .await
                    .unwrap();
                let sum = if confirmed { request.a + request.b } else { 0 };

                responder.respond(sum);
            });
        });

        let client_transport = client_prepared.start().unwrap();
        let server_transport = server_prepared.start().unwrap();

        let sum = client_channel
            .send(&calculator_client::Add { a: 19, b: 23 })
            .unwrap()
            .await
            .unwrap();

        assert_eq!(sum, 42);

        client_transport.drain().await.unwrap();
        server_transport.drain().await.unwrap();
    });
}

#[test]
fn should_report_http_refusal_status_on_rejected_path_or_origin() {
    LocalRuntime::run(async {
        let options = ProviderOptions::default()
            .with_origin(OriginPolicy::Exact("http://allowed.test".to_owned()));
        let server = WebSocketListener::bind("127.0.0.1:0", options)
            .await
            .unwrap();

        let bad_path = WebSocketConnector::connect(
            &format!("ws://{}/wrong", server.local_addr()),
            &ClientOptions::default(),
        )
        .await
        .expect_err("wrong path should be refused");

        assert_eq!(bad_path.http_status(), Some(404));

        let bad_origin = WebSocketConnector::connect(
            &format!("ws://{}/duplex", server.local_addr()),
            &ClientOptions::default().with_header("origin", "http://evil.test"),
        )
        .await
        .expect_err("wrong origin should be refused");

        assert_eq!(bad_origin.http_status(), Some(403));
    });
}

#[test]
fn should_cancel_dial_cleanly_when_dropped() {
    LocalRuntime::run(async {
        // Bind a TCP listener that accepts sockets without ever replying to the HTTP upgrade.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let accept_task = tokio::task::spawn_local(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 256];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut buf).await;

            tokio::io::AsyncReadExt::read(&mut socket, &mut buf)
                .await
                .unwrap()
        });

        let url = format!("ws://{address}/duplex");
        let client_options = ClientOptions::default();
        let connect_future = WebSocketConnector::connect(&url, &client_options);
        let timed_out = tokio::time::timeout(std::time::Duration::from_millis(25), connect_future)
            .await
            .is_err();

        assert!(timed_out);

        // Dropping the dial future must close the underlying TCP socket cleanly.
        assert_eq!(accept_task.await.unwrap(), 0);
    });
}

#[test]
fn should_abort_partial_setup_when_prepared_client_transport_drops_unstarted() {
    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .unwrap();
        let url = format!("ws://{}/duplex", server.local_addr());

        let client_options = ClientOptions::default();
        let (client_prepared, server_prepared) = tokio::join!(
            WebSocketConnector::prepare(&url, &client_options, TransportOptions::default()),
            server.accept(),
        );
        let client_prepared = client_prepared.unwrap();
        let server_prepared = server_prepared.unwrap();

        let client_channel = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let server_channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            server_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let _server_transport = server_prepared.start().unwrap();

        drop(client_prepared);

        assert_eq!(client_channel.close_event().await, ErrorCode::ClosedChannel);
        assert_eq!(
            server_channel.close_event().await,
            ErrorCode::ConnectionLoss
        );
    });
}

#[cfg(feature = "security")]
#[test]
fn should_support_noise_security_over_loopback_ws() {
    LocalRuntime::run(async {
        let client_identity = [11u8; 32];
        let server_identity = [22u8; 32];
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let url = format!("ws://{address}/duplex");

        let server_task = tokio::task::spawn_local(async move {
            let (tcp, _) = listener.accept().await.unwrap();

            duplex_provider_driver_websocket::UpgradeHandshake::accept(
                tcp,
                &ProviderOptions::default(),
            )
            .await
            .unwrap()
        });

        let client_security = Security::new(SecurityRole::Initiator)
            .with_identity(client_identity)
            .with_pinned_keys(vec![Security::derive_public_key(server_identity)]);
        let server_security = Security::new(SecurityRole::Responder)
            .with_identity(server_identity)
            .with_pinned_keys(vec![Security::derive_public_key(client_identity)]);

        let client_prepared = WebSocketConnector::prepare_with_security(
            &url,
            &ClientOptions::default(),
            client_security,
            TransportOptions::default(),
        )
        .await
        .unwrap();
        let server_connection = server_task.await.unwrap();
        let server_prepared =
            duplex_provider_driver_websocket::ProviderConnection::adopt_connection_with_security(
                server_connection,
                server_security,
                TransportOptions::default(),
            );

        let client_channel = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let server_channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            server_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        server_channel.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b);
        });

        let _client_transport = client_prepared.start().unwrap();
        let _server_transport = server_prepared.start().unwrap();

        let sum = client_channel
            .send(&calculator_client::Add { a: 7, b: 8 })
            .unwrap()
            .await
            .unwrap();

        assert_eq!(sum, 15);
    });
}
