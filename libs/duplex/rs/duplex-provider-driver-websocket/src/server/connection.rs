use duplex_core::ErrorCode;
#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{
    Driver, DriverCapabilities, PreparedTransport, Transport, TransportOptions,
};
use duplex_transport_websocket::{
    MessageLimits, WebSocketConnection, WebSocketDriver, WebSocketFamily,
};
use futures_util::{Sink, Stream};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Bytes;

use crate::ProviderWebSocket;

pub struct ProviderConnection;

impl ProviderConnection {
    pub fn adopt_connection(
        connection: WebSocketConnection,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ProviderWebSocket>> {
        connection.prepare(ProviderWebSocket, transport_options)
    }

    #[cfg(feature = "security")]
    pub fn adopt_connection_with_security(
        connection: WebSocketConnection,
        security: Security,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ProviderWebSocket>> {
        connection.prepare_with_security(ProviderWebSocket, security, transport_options)
    }

    /// See [`WebSocketConnection::from_stream`]. The caller must validate the path and origin before
    /// the upgrade.
    pub fn adopt_stream<S>(
        stream: WebSocketStream<S>,
        limits: MessageLimits,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ProviderWebSocket>>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        Self::adopt_connection(
            WebSocketConnection::from_stream(stream, limits),
            transport_options,
        )
    }

    /// See [`WebSocketConnection::from_parts`]. The caller must validate the path and origin before
    /// the upgrade.
    pub fn adopt_parts<E: 'static>(
        reader: impl Stream<Item = Result<Bytes, E>> + 'static,
        writer: impl Sink<Bytes> + 'static,
        limits: MessageLimits,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ProviderWebSocket>> {
        Self::adopt_connection(
            WebSocketConnection::from_parts(reader, writer, limits),
            transport_options,
        )
    }

    /// Configures and starts the transport, then retains the returned handles until it ends.
    /// Dropping the future ends the transport with `ClosedChannel`.
    pub async fn serve<R, H, E>(
        owner: PreparedTransport<WebSocketDriver<R>>,
        configure: impl FnOnce(&Transport<WebSocketDriver<R>>) -> Result<H, E>,
    ) where
        R: DriverCapabilities<TransportKind = WebSocketFamily>,
    {
        let Ok(_handles) = configure(owner.transport()) else {
            return;
        };
        let Ok(transport) = owner.start() else {
            return;
        };
        let connection = ServerTransport(transport);

        connection.0.driver().await_disconnect().await;
    }
}

struct ServerTransport<D: Driver>(Transport<D>);

impl<D: Driver> Drop for ServerTransport<D> {
    fn drop(&mut self) {
        if self.0.end_reason().is_none() {
            self.0
                .downgrade()
                .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
        }
    }
}
