use std::io;
use std::net::SocketAddr;

use duplex_provider_tokio::Acceptor;
use duplex_transport::{PreparedTransport, TransportOptions};
use duplex_transport_websocket::{WebSocketConnection, WebSocketDriver};
use tokio::net::{TcpListener, ToSocketAddrs};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{self, JoinHandle, JoinSet};

use super::upgrade::ConnectionLimiter;
use crate::{ProviderConnection, ProviderOptions, ProviderWebSocket};

/// Upgrades connections on the current `LocalSet`. Dropping it closes the listener and cancels
/// unfinished upgrades. Accepted connections stay open.
pub struct WebSocketListener {
    address: SocketAddr,
    transport_options: TransportOptions,
    connections: UnboundedReceiver<WebSocketConnection>,
    listen_task: JoinHandle<()>,
}

impl WebSocketListener {
    pub async fn bind(address: impl ToSocketAddrs, options: ProviderOptions) -> io::Result<Self> {
        Self::bind_with_options(address, options, TransportOptions::default()).await
    }

    pub async fn bind_with_options(
        address: impl ToSocketAddrs,
        options: ProviderOptions,
        transport_options: TransportOptions,
    ) -> io::Result<Self> {
        Self::from_listener(
            TcpListener::bind(address).await?,
            options,
            transport_options,
        )
    }

    pub fn from_listener(
        listener: TcpListener,
        options: ProviderOptions,
        transport_options: TransportOptions,
    ) -> io::Result<Self> {
        let address = listener.local_addr()?;
        let (connection_sender, connections) = mpsc::unbounded_channel();
        let listen_task = task::spawn_local(Self::listen(
            Acceptor::new(listener),
            ConnectionLimiter::new(options),
            connection_sender,
        ));

        Ok(Self {
            address,
            transport_options,
            connections,
            listen_task,
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }

    pub async fn accept(
        &mut self,
    ) -> Option<PreparedTransport<WebSocketDriver<ProviderWebSocket>>> {
        let connection = self.accept_connection().await?;

        Some(ProviderConnection::adopt_connection(
            connection,
            self.transport_options.clone(),
        ))
    }

    /// The caller selects the roles, security and transport options.
    pub async fn accept_connection(&mut self) -> Option<WebSocketConnection> {
        self.connections.recv().await
    }

    async fn listen(
        acceptor: Acceptor,
        limiter: ConnectionLimiter,
        connections: UnboundedSender<WebSocketConnection>,
    ) {
        let mut upgrades = JoinSet::new();

        loop {
            tokio::select! {
                (stream, _) = acceptor.accept() => {
                    let limiter = limiter.clone();
                    let connections = connections.clone();

                    upgrades.spawn_local(async move {
                        if let Some(connection) = limiter.accept(stream).await {
                            let _ = connections.send(connection);
                        }
                    });
                }
                Some(_) = upgrades.join_next() => {}
            }
        }
    }
}

impl Drop for WebSocketListener {
    fn drop(&mut self) {
        self.listen_task.abort();
    }
}
