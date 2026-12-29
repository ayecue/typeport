mod family;
mod message;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

pub use family::WebSocketFamily;
pub use message::{DEFAULT_MAX_BATCH, DEFAULT_MAX_PENDING_BYTES, MessageLimits};
#[cfg(not(target_arch = "wasm32"))]
pub use native::{WebSocketConnection, WebSocketDriver};
#[cfg(target_arch = "wasm32")]
pub use web::{BrowserConnection, WebSocketDriver};
