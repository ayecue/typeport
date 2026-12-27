use duplex_channel::ChannelOptions;
use duplex_client_driver_websocket::{ClientOptions, ClientWebSocket, WebSocketConnector};
use duplex_core::Capabilities;
use duplex_provider_driver_websocket::{ProviderOptions, ProviderWebSocket, UpgradeHandshake};
use duplex_test_support::fixtures::{calculator_client, calculator_provider};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{ClientProviderPair, Driver, TransportOptions};
use duplex_transport_websocket::WebSocketDriver;
use tokio::net::TcpListener;

#[test]
fn should_host_both_client_and_provider_on_one_mixed_websocket_connection() {
    assert_eq!(
        WebSocketDriver::<ClientProviderPair<ClientWebSocket, ProviderWebSocket>>::CAPABILITIES,
        Capabilities::DUPLEX
    );

    LocalRuntime::run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let url = format!("ws://{address}/duplex");

        let server_accept = async {
            let (tcp, _) = listener.accept().await.unwrap();

            UpgradeHandshake::accept(tcp, &ProviderOptions::default())
                .await
                .unwrap()
        };

        let client_options = ClientOptions::default();
        let (dialed, accepted) = tokio::join!(
            WebSocketConnector::connect(&url, &client_options),
            server_accept,
        );
        let dialed = dialed.unwrap();

        // Combine client and provider permissions explicitly on each peer's single connection.
        let peer_a_prepared = dialed.prepare(
            ClientProviderPair::new(ClientWebSocket, ProviderWebSocket),
            TransportOptions::default(),
        );
        let peer_b_prepared = accepted.prepare(
            ClientProviderPair::new(ClientWebSocket, ProviderWebSocket),
            TransportOptions::default(),
        );

        let a_client = duplex_client::Client::<calculator_client::User, _>::new(
            peer_a_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let a_provider = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            peer_a_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        a_provider.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b + 100);
        });

        let b_client = duplex_client::Client::<calculator_client::User, _>::new(
            peer_b_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let b_provider = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            peer_b_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        b_provider.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b);
        });

        let _peer_a = peer_a_prepared.start().unwrap();
        let _peer_b = peer_b_prepared.start().unwrap();

        let (from_b, from_a) = tokio::join!(
            a_client
                .send(&calculator_client::Add { a: 2, b: 3 })
                .unwrap(),
            b_client
                .send(&calculator_client::Add { a: 4, b: 5 })
                .unwrap(),
        );

        assert_eq!(from_b.unwrap(), 5);
        assert_eq!(from_a.unwrap(), 109);
    });
}

#[test]
fn should_allow_provider_over_dialed_connection_and_client_over_accepted_connection() {
    LocalRuntime::run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let url = format!("ws://{address}/duplex");

        let server_accept = async {
            let (tcp, _) = listener.accept().await.unwrap();

            UpgradeHandshake::accept(tcp, &ProviderOptions::default())
                .await
                .unwrap()
        };

        let client_options = ClientOptions::default();
        let (dialed, accepted) = tokio::join!(
            WebSocketConnector::connect(&url, &client_options),
            server_accept,
        );

        // Role permission is independent of who dialed TCP/WebSocket.
        let dialed_provider = dialed
            .unwrap()
            .prepare(ProviderWebSocket, TransportOptions::default());
        let accepted_client = accepted.prepare(ClientWebSocket, TransportOptions::default());

        let provider = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            dialed_provider.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        provider.handle(|request: calculator_provider::Add, responder, _| {
            responder.respond(request.a + request.b);
        });

        let client = duplex_client::Client::<calculator_client::User, _>::new(
            accepted_client.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();

        let _provider_transport = dialed_provider.start().unwrap();
        let _client_transport = accepted_client.start().unwrap();

        let sum = client
            .send(&calculator_client::Add { a: 10, b: 20 })
            .unwrap()
            .await
            .unwrap();

        assert_eq!(sum, 30);
    });
}
