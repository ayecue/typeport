use std::sync::Arc;

use duplex_transport_websocket::WebSocketConnection;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::{ProviderOptions, UpgradeHandshake};

/// Shares one connection limit between all workers of a listener.
#[derive(Clone)]
pub(in crate::server) struct ConnectionLimiter {
    options: Arc<ProviderOptions>,
    permits: Option<Arc<Semaphore>>,
}

impl ConnectionLimiter {
    pub(in crate::server) fn new(options: ProviderOptions) -> Self {
        let permits = options
            .max_connections
            .map(|limit| Arc::new(Semaphore::new(limit.min(Semaphore::MAX_PERMITS))));

        Self {
            options: Arc::new(options),
            permits,
        }
    }

    pub(in crate::server) async fn accept(&self, stream: TcpStream) -> Option<WebSocketConnection> {
        if self.options.nodelay {
            let _ = stream.set_nodelay(true);
        }

        let Some(permits) = &self.permits else {
            return UpgradeHandshake::accept(stream, &self.options).await.ok();
        };
        let Ok(permit) = Arc::clone(permits).try_acquire_owned() else {
            UpgradeHandshake::refuse(stream, StatusCode::SERVICE_UNAVAILABLE).await;

            return None;
        };

        UpgradeHandshake::accept(stream, &self.options)
            .await
            .ok()
            .map(|connection| connection.with_resource(permit))
    }
}
