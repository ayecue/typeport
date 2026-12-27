use duplex_client_driver_websocket::ClientWebSocket;
use duplex_provider_driver_websocket::ProviderWebSocket;
use duplex_transport::{ClientProviderPair, Transport, TransportOptions};
use duplex_transport_websocket::{MessageLimits, WebSocketConnection, WebSocketDriver};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::Role;

const PIPE_BYTES: usize = 1024;

pub type MixedTransport =
    Transport<WebSocketDriver<ClientProviderPair<ClientWebSocket, ProviderWebSocket>>>;

pub struct PairFixture;

impl PairFixture {
    pub async fn create_mixed() -> (MixedTransport, MixedTransport) {
        let (near, far) = tokio::io::duplex(PIPE_BYTES);

        (
            Self::start(near, Role::Client).await,
            Self::start(far, Role::Server).await,
        )
    }

    async fn start(stream: tokio::io::DuplexStream, role: Role) -> MixedTransport {
        let limits = MessageLimits::default();
        let config = limits.create_websocket_config();
        let socket = WebSocketStream::from_raw_socket(stream, role, Some(config)).await;

        WebSocketConnection::from_stream(socket, limits)
            .prepare(
                ClientProviderPair::new(ClientWebSocket, ProviderWebSocket),
                TransportOptions::default(),
            )
            .start()
            .unwrap()
    }
}
