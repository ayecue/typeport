use std::io;
use std::net::SocketAddr;

use duplex_channel::ChannelOptions;
use duplex_client_driver_websocket::{
    ClientOptions, ClientWebSocketDriver, ConnectError, WebSocketConnector,
};
use duplex_provider_driver_websocket::{
    OriginPolicy, ProviderConnection, ProviderOptions, WebSocketListener,
};
use duplex_transport::{PreparedTransport, TransportOptions};

use super::calculator::attach_all_providers;
use super::security::TestSecurity;

pub struct WebSocketTestProvider {
    listener: WebSocketListener,
    secure: bool,
    signed_batches: bool,
}

impl WebSocketTestProvider {
    pub async fn bind(
        secure: bool,
        signed_batches: bool,
        origin: OriginPolicy,
    ) -> io::Result<Self> {
        let options = ProviderOptions::default().with_origin(origin);
        let listener = WebSocketListener::bind("127.0.0.1:0", options).await?;

        Ok(Self {
            listener,
            secure,
            signed_batches,
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.listener.local_addr()
    }

    pub async fn serve(&mut self) {
        while let Some(connection) = self.listener.accept_connection().await {
            let owner = if self.secure {
                ProviderConnection::adopt_connection_with_security(
                    connection,
                    TestSecurity::provider_noise(self.signed_batches),
                    TransportOptions::default(),
                )
            } else {
                ProviderConnection::adopt_connection(connection, TransportOptions::default())
            };
            let bundle = attach_all_providers(
                owner.transport(),
                ChannelOptions {
                    stream_window: Some(8),
                    ..ChannelOptions::default()
                },
                self.secure,
            );

            if let Ok(transport) = owner.start() {
                tokio::task::spawn_local(async move {
                    let _transport = transport;
                    let bundle = bundle;

                    bundle.calculator.close_event().await;
                });
            }
        }
    }
}

pub struct WebSocketTestClient;

impl WebSocketTestClient {
    pub async fn prepare(
        url: &str,
        secure: bool,
        signed_batches: bool,
        untrusted: bool,
    ) -> Result<PreparedTransport<ClientWebSocketDriver>, ConnectError> {
        if secure {
            let security = if untrusted {
                TestSecurity::untrusted_client_noise(signed_batches)
            } else {
                TestSecurity::client_noise(signed_batches)
            };

            WebSocketConnector::prepare_with_security(
                url,
                &ClientOptions::default(),
                security,
                TransportOptions::default(),
            )
            .await
        } else {
            WebSocketConnector::prepare(url, &ClientOptions::default(), TransportOptions::default())
                .await
        }
    }
}
