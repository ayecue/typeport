mod error;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod options;
mod role;
#[cfg(target_arch = "wasm32")]
mod web;

pub use duplex_transport_websocket::{
    DEFAULT_MAX_BATCH, DEFAULT_MAX_PENDING_BYTES, MessageLimits, WebSocketDriver, WebSocketFamily,
};
pub use error::ConnectError;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{TlsConfig, WebSocketConnector};
pub use options::{ClientOptions, WebSocketEndpoint};
pub use role::{ClientWebSocket, ClientWebSocketDriver};
#[cfg(target_arch = "wasm32")]
pub use web::BrowserConnector;
