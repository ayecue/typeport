#[cfg(not(target_arch = "wasm32"))]
use std::io;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConnectError {
    #[error("invalid WebSocket URL: {0}")]
    InvalidUrl(String),
    #[error("unsupported WebSocket URL scheme: {0}")]
    UnsupportedScheme(String),
    #[cfg(not(target_arch = "wasm32"))]
    #[error("invalid HTTP header `{name}`: {detail}")]
    InvalidHeader { name: String, detail: String },
    #[cfg(not(target_arch = "wasm32"))]
    #[error("invalid TLS server name: {0}")]
    InvalidServerName(String),
    #[cfg(not(target_arch = "wasm32"))]
    #[error("TCP connection failed: {0}")]
    Io(#[source] io::Error),
    #[cfg(not(target_arch = "wasm32"))]
    #[error("TLS handshake failed: {0}")]
    Tls(#[source] io::Error),
    #[cfg(not(target_arch = "wasm32"))]
    #[error("WebSocket handshake failed: {0}")]
    Handshake(#[source] Box<tokio_tungstenite::tungstenite::Error>),
}

impl ConnectError {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn http_status(&self) -> Option<u16> {
        match self {
            Self::Handshake(error) => match &**error {
                tokio_tungstenite::tungstenite::Error::Http(response) => {
                    Some(response.status().as_u16())
                }
                _ => None,
            },
            _ => None,
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "tests/error.rs"]
mod tests;
