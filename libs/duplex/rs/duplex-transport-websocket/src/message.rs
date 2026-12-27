#[cfg(not(target_arch = "wasm32"))]
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

const MEBIBYTE: usize = 1024 * 1024;

pub const DEFAULT_MAX_BATCH: usize = 16 * MEBIBYTE;
pub const DEFAULT_MAX_PENDING_BYTES: usize = 16 * MEBIBYTE;

#[cfg(not(target_arch = "wasm32"))]
const READ_BUFFER_BYTES: usize = 16 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const WRITE_BUFFER_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageLimits {
    pub max_batch: usize,
    /// Includes the batch headers and any security overhead. A single record
    /// over this limit ends the transport with `Overload`, even if each
    /// constituent message would fit separately.
    pub max_pending_bytes: usize,
}

impl Default for MessageLimits {
    fn default() -> Self {
        Self {
            max_batch: DEFAULT_MAX_BATCH,
            max_pending_bytes: DEFAULT_MAX_PENDING_BYTES,
        }
    }
}

impl MessageLimits {
    pub const fn new(max_batch: usize, max_pending_bytes: usize) -> Self {
        Self {
            max_batch,
            max_pending_bytes,
        }
    }

    #[must_use]
    pub const fn with_max_batch(mut self, max_batch: usize) -> Self {
        self.max_batch = max_batch;

        self
    }

    #[must_use]
    pub const fn with_max_pending_bytes(mut self, max_pending_bytes: usize) -> Self {
        self.max_pending_bytes = max_pending_bytes;

        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn create_websocket_config(&self) -> WebSocketConfig {
        WebSocketConfig::default()
            .read_buffer_size(READ_BUFFER_BYTES)
            .write_buffer_size(WRITE_BUFFER_BYTES)
            .max_message_size(Some(self.max_batch))
            .max_frame_size(Some(self.max_batch))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "tests/message.rs"]
mod tests;
