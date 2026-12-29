use std::net::SocketAddr;
use std::time::Duration;

use duplex_provider_driver_websocket::{
    MessageLimits, ProviderConnection, ProviderWebSocketDriver,
};
use duplex_transport::{PreparedTransport, TransportOptions};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Error;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::StatusCode;

pub const DEADLINE: Duration = Duration::from_secs(10);

pub struct RawWebSocketClient;

impl RawWebSocketClient {
    pub async fn connect(
        address: SocketAddr,
        path: &str,
        origin: Option<&str>,
    ) -> Result<WebSocketStream<TcpStream>, Error> {
        let stream = TcpStream::connect(address)
            .await
            .expect("TCP connection failed");
        let mut request = format!("ws://{address}{path}")
            .into_client_request()
            .expect("invalid WebSocket URL");

        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("origin", origin.parse().expect("invalid Origin header"));
        }

        tokio_tungstenite::client_async(request, stream)
            .await
            .map(|(socket, _)| socket)
    }

    pub fn refusal_status<T>(result: Result<T, Error>) -> Option<StatusCode> {
        match result {
            Err(Error::Http(response)) => Some(response.status()),
            _ => None,
        }
    }

    pub async fn accept_upgraded(
        listener: &TcpListener,
    ) -> PreparedTransport<ProviderWebSocketDriver> {
        let (stream, _) = listener.accept().await.expect("TCP accept failed");
        let socket = tokio_tungstenite::accept_async(stream)
            .await
            .expect("WebSocket handshake failed");

        ProviderConnection::adopt_stream(
            socket,
            MessageLimits::default().with_max_pending_bytes(1 << 20),
            TransportOptions::default(),
        )
    }
}
