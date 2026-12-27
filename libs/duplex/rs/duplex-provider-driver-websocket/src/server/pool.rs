use duplex_provider_tokio::Server;
use duplex_tokio::WorkerPool;
use duplex_transport::{DriverCapabilities, PreparedTransport, Transport, TransportOptions};
use duplex_transport_websocket::{WebSocketConnection, WebSocketDriver, WebSocketFamily};
use tokio::net::TcpListener;

use super::upgrade::ConnectionLimiter;
use crate::{ProviderConnection, ProviderOptions, ProviderWebSocket};

pub struct WebSocketServer;

impl WebSocketServer {
    /// Configures each connection on its worker before any input and retains the returned handles
    /// until it ends. A failed factory refuses only that connection. Dropping the future closes the
    /// listener and ends its connections with `ClosedChannel`.
    pub async fn serve_tcp<F, H, E>(
        pool: &WorkerPool,
        listener: TcpListener,
        options: ProviderOptions,
        configure: F,
    ) where
        F: Fn(&Transport<WebSocketDriver<ProviderWebSocket>>) -> Result<H, E>
            + Clone
            + Send
            + 'static,
        H: 'static,
    {
        Self::serve_tcp_with_preparation(
            pool,
            listener,
            options,
            |connection| {
                ProviderConnection::adopt_connection(connection, TransportOptions::default())
            },
            configure,
        )
        .await;
    }

    /// `prepare` runs once per connection on its worker, so each can own a fresh security session.
    /// It also selects the roles, such as `ClientProviderPair`.
    pub async fn serve_tcp_with_preparation<R, P, F, H, E>(
        pool: &WorkerPool,
        listener: TcpListener,
        options: ProviderOptions,
        prepare: P,
        configure: F,
    ) where
        R: DriverCapabilities<TransportKind = WebSocketFamily>,
        P: Fn(WebSocketConnection) -> PreparedTransport<WebSocketDriver<R>>
            + Clone
            + Send
            + 'static,
        F: Fn(&Transport<WebSocketDriver<R>>) -> Result<H, E> + Clone + Send + 'static,
        H: 'static,
    {
        let limiter = ConnectionLimiter::new(options);

        Server::serve_tcp(pool, listener, move |stream| {
            let limiter = limiter.clone();
            let prepare = prepare.clone();
            let configure = configure.clone();

            async move {
                if let Some(connection) = limiter.accept(stream).await {
                    ProviderConnection::serve(prepare(connection), configure).await;
                }
            }
        })
        .await;
    }
}
