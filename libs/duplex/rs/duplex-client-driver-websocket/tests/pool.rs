use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_websocket::{ClientOptions, WebSocketConnector};
use duplex_provider::Provider;
use duplex_provider_driver_websocket::{ProviderConnection, ProviderOptions, WebSocketServer};
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use duplex_tokio::WorkerPool;
use duplex_transport::{Security, SecurityRole, TransportOptions};
use tokio::net::TcpListener;
use tokio::time::timeout;

use crate::support::pressure::DEADLINE;

#[test]
fn should_prepare_a_fresh_security_session_for_each_pooled_connection() {
    const CLIENT_IDENTITY: [u8; 32] = [11; 32];
    const SERVER_IDENTITY: [u8; 32] = [22; 32];

    LocalRuntime::run(async {
        let pool = WorkerPool::start(2).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/duplex", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            WebSocketServer::serve_tcp_with_preparation(
                &pool,
                listener,
                ProviderOptions::default(),
                |connection| {
                    ProviderConnection::adopt_connection_with_security(
                        connection,
                        Security::new(SecurityRole::Responder)
                            .with_identity(SERVER_IDENTITY)
                            .with_pinned_keys(vec![Security::derive_public_key(CLIENT_IDENTITY)]),
                        TransportOptions::default(),
                    )
                },
                |transport| {
                    let mut calculator = Provider::<Calculator, _>::new(
                        transport,
                        ChannelOptions::without_health_checks(),
                    );

                    Adder.attach(&mut calculator);

                    calculator.listen()
                },
            )
            .await;
        });

        for a in 0..3 {
            let prepared = WebSocketConnector::prepare_with_security(
                &url,
                &ClientOptions::default(),
                Security::new(SecurityRole::Initiator)
                    .with_identity(CLIENT_IDENTITY)
                    .with_pinned_keys(vec![Security::derive_public_key(SERVER_IDENTITY)]),
                TransportOptions::default(),
            )
            .await
            .unwrap();
            let user = Client::<User, _>::new(
                prepared.transport(),
                ChannelOptions::without_health_checks(),
            )
            .connect()
            .unwrap();
            let _transport = prepared.start().unwrap();
            let sum = user.send(&Add { a, b: 1 }).unwrap();

            assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(a + 1));
        }

        server.abort();
    });
}
