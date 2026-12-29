use duplex_tokio::WorkerPool;
use duplex_transport::Transport;
use tokio::net::TcpListener;

use crate::connection::Connection;
use crate::{ProviderStream, StreamDriver, StreamOptions};

pub struct Server;

impl Server {
    /// Configure one connection on its worker before any input. A failed factory rejects only that socket.
    pub async fn serve_tcp<F, H, E>(pool: &WorkerPool, listener: TcpListener, configure: F)
    where
        F: Fn(&Transport<StreamDriver<ProviderStream>>) -> Result<H, E> + Clone + Send + 'static,
        H: 'static,
    {
        Self::serve_tcp_with_options(pool, listener, StreamOptions::default, configure).await;
    }

    /// The options factory also runs locally so each connection can own a fresh security session.
    pub async fn serve_tcp_with_options<F, H, E>(
        pool: &WorkerPool,
        listener: TcpListener,
        options: impl Fn() -> StreamOptions + Clone + Send + 'static,
        configure: F,
    ) where
        F: Fn(&Transport<StreamDriver<ProviderStream>>) -> Result<H, E> + Clone + Send + 'static,
        H: 'static,
    {
        duplex_provider_tokio::Server::serve_tcp(pool, listener, move |stream| {
            let configure = configure.clone();
            let options = options();

            async move {
                let Ok(owner) = ProviderStream::prepare_tcp(stream, options) else {
                    return;
                };

                Connection::serve(owner, configure).await;
            }
        })
        .await;
    }
}
