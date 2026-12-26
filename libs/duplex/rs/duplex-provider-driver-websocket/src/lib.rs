#![cfg(not(target_arch = "wasm32"))]

mod options;
mod origin;
mod role;
mod server;

pub use duplex_transport_websocket::{
    DEFAULT_MAX_BATCH, DEFAULT_MAX_PENDING_BYTES, MessageLimits, WebSocketConnection,
    WebSocketDriver, WebSocketFamily,
};
pub use options::ProviderOptions;
pub use origin::OriginPolicy;
pub use role::{ProviderWebSocket, ProviderWebSocketDriver};
pub use server::{
    ProviderConnection, UpgradeError, UpgradeHandshake, WebSocketListener, WebSocketServer,
};
