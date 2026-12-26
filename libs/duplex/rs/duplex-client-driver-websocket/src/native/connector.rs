#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{PreparedTransport, TransportOptions};
use duplex_transport_websocket::{MessageLimits, WebSocketConnection, WebSocketDriver};
use futures_util::{Sink, Stream};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Bytes;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::header::{HeaderName, HeaderValue};

use super::TlsConfig;
use crate::{ClientOptions, ClientWebSocket, ConnectError, WebSocketEndpoint};

pub struct WebSocketConnector;

impl WebSocketConnector {
    /// Dropping the future cancels the dial and closes the socket. No timeout applies.
    pub async fn connect(
        url: &str,
        options: &ClientOptions,
    ) -> Result<WebSocketConnection, ConnectError> {
        let endpoint = WebSocketEndpoint::parse(url)?;
        let request = Self::build_request(&endpoint, options)?;
        let tcp = TcpStream::connect((endpoint.host(), endpoint.port()))
            .await
            .map_err(ConnectError::Io)?;

        if options.nodelay {
            let _ = tcp.set_nodelay(true);
        }

        Self::upgrade(&endpoint, request, tcp, options).await
    }

    /// Runs the handshakes for `url` over an existing stream, such as a proxy tunnel. The `wss`
    /// scheme adds TLS.
    pub async fn connect_stream<S>(
        url: &str,
        stream: S,
        options: &ClientOptions,
    ) -> Result<WebSocketConnection, ConnectError>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        let endpoint = WebSocketEndpoint::parse(url)?;
        let request = Self::build_request(&endpoint, options)?;

        Self::upgrade(&endpoint, request, stream, options).await
    }

    async fn upgrade<S>(
        endpoint: &WebSocketEndpoint,
        request: Request,
        stream: S,
        options: &ClientOptions,
    ) -> Result<WebSocketConnection, ConnectError>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        if endpoint.is_tls() {
            let stream = TlsConfig::connect(stream, endpoint.host(), options.tls.as_ref()).await?;

            Self::handshake(request, stream, options.limits).await
        } else {
            Self::handshake(request, stream, options.limits).await
        }
    }

    pub async fn prepare(
        url: &str,
        options: &ClientOptions,
        transport_options: TransportOptions,
    ) -> Result<PreparedTransport<WebSocketDriver<ClientWebSocket>>, ConnectError> {
        let connection = Self::connect(url, options).await?;

        Ok(Self::adopt_connection(connection, transport_options))
    }

    #[cfg(feature = "security")]
    pub async fn prepare_with_security(
        url: &str,
        options: &ClientOptions,
        security: Security,
        transport_options: TransportOptions,
    ) -> Result<PreparedTransport<WebSocketDriver<ClientWebSocket>>, ConnectError> {
        let connection = Self::connect(url, options).await?;

        Ok(Self::adopt_connection_with_security(
            connection,
            security,
            transport_options,
        ))
    }

    pub fn adopt_connection(
        connection: WebSocketConnection,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>> {
        connection.prepare(ClientWebSocket, transport_options)
    }

    #[cfg(feature = "security")]
    pub fn adopt_connection_with_security(
        connection: WebSocketConnection,
        security: Security,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>> {
        connection.prepare_with_security(ClientWebSocket, security, transport_options)
    }

    pub fn adopt_stream<S>(
        stream: WebSocketStream<S>,
        limits: MessageLimits,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        Self::adopt_connection(
            WebSocketConnection::from_stream(stream, limits),
            transport_options,
        )
    }

    pub fn adopt_parts<E: 'static>(
        reader: impl Stream<Item = Result<Bytes, E>> + 'static,
        writer: impl Sink<Bytes> + 'static,
        limits: MessageLimits,
        transport_options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<ClientWebSocket>> {
        Self::adopt_connection(
            WebSocketConnection::from_parts(reader, writer, limits),
            transport_options,
        )
    }

    fn build_request(
        endpoint: &WebSocketEndpoint,
        options: &ClientOptions,
    ) -> Result<Request, ConnectError> {
        let mut request = endpoint
            .url()
            .into_client_request()
            .map_err(|error| ConnectError::InvalidUrl(error.to_string()))?;

        for (name, value) in &options.headers {
            let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|error| {
                ConnectError::InvalidHeader {
                    name: name.clone(),
                    detail: error.to_string(),
                }
            })?;
            let header_value =
                HeaderValue::from_str(value).map_err(|error| ConnectError::InvalidHeader {
                    name: name.clone(),
                    detail: error.to_string(),
                })?;

            request.headers_mut().append(header_name, header_value);
        }

        Ok(request)
    }

    async fn handshake<S>(
        request: Request,
        stream: S,
        limits: MessageLimits,
    ) -> Result<WebSocketConnection, ConnectError>
    where
        S: AsyncRead + AsyncWrite + Unpin + 'static,
    {
        let (socket, _) = tokio_tungstenite::client_async_with_config(
            request,
            stream,
            Some(limits.create_websocket_config()),
        )
        .await
        .map_err(|error| ConnectError::Handshake(Box::new(error)))?;

        Ok(WebSocketConnection::from_stream(socket, limits))
    }
}
