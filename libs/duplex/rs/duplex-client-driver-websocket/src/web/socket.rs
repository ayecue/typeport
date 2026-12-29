#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{PreparedTransport, TransportOptions};
use duplex_transport_websocket::{BrowserConnection, MessageLimits, WebSocketDriver};
use web_sys::WebSocket;

use crate::{ClientOptions, ClientWebSocket, ConnectError, WebSocketEndpoint};

pub struct BrowserConnector;

impl BrowserConnector {
    /// Opens the WebSocket when the prepared transport starts.
    pub fn create_connection(
        url: &str,
        options: &ClientOptions,
    ) -> Result<BrowserConnection, ConnectError> {
        let endpoint = WebSocketEndpoint::parse(url)?;

        Ok(BrowserConnection::from_url(
            endpoint.url().to_owned(),
            options.limits,
        ))
    }

    pub fn prepare(
        url: &str,
        options: &ClientOptions,
        transport_options: TransportOptions,
    ) -> Result<PreparedTransport<WebSocketDriver<ClientWebSocket>>, ConnectError> {
        let connection = Self::create_connection(url, options)?;

        Ok(connection.prepare(ClientWebSocket, transport_options))
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security(
        url: &str,
        options: &ClientOptions,
        security: Security,
        transport_options: TransportOptions,
    ) -> Result<PreparedTransport<WebSocketDriver<ClientWebSocket>>, ConnectError> {
        let connection = Self::create_connection(url, options)?;

        Ok(connection.prepare_with_security(ClientWebSocket, security, transport_options))
    }

    pub fn adopt_socket(
        socket: WebSocket,
        limits: MessageLimits,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>> {
        BrowserConnection::from_socket(socket, limits).prepare(ClientWebSocket, transport_options)
    }

    #[cfg(feature = "security")]
    pub fn adopt_socket_with_security(
        socket: WebSocket,
        limits: MessageLimits,
        security: Security,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>> {
        BrowserConnection::from_socket(socket, limits).prepare_with_security(
            ClientWebSocket,
            security,
            transport_options,
        )
    }
}
