use std::fmt;

#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{DriverCapabilities, PreparedTransport, TransportOptions};
use web_sys::WebSocket;

use super::WebSocketDriver;
use crate::{MessageLimits, WebSocketFamily};

pub(super) enum BrowserSource {
    Url(String),
    Socket(WebSocket),
}

/// A browser WebSocket or URL that can be bound to one transport.
pub struct BrowserConnection {
    pub(super) source: BrowserSource,
    pub(super) limits: MessageLimits,
}

impl BrowserConnection {
    /// Opens the WebSocket when the prepared transport starts.
    pub fn from_url(url: impl Into<String>, limits: MessageLimits) -> Self {
        Self {
            source: BrowserSource::Url(url.into()),
            limits,
        }
    }

    /// Replaces the socket's event handler properties when the prepared transport starts. Messages
    /// received earlier are lost.
    pub fn from_socket(socket: WebSocket, limits: MessageLimits) -> Self {
        Self {
            source: BrowserSource::Socket(socket),
            limits,
        }
    }

    pub fn limits(&self) -> MessageLimits {
        self.limits
    }

    pub fn prepare<R: DriverCapabilities<TransportKind = WebSocketFamily>>(
        self,
        roles: R,
        options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<R>> {
        WebSocketDriver::prepare(roles, self, options)
    }

    #[cfg(feature = "security")]
    pub fn prepare_with_security<R: DriverCapabilities<TransportKind = WebSocketFamily>>(
        self,
        roles: R,
        security: Security,
        options: TransportOptions,
    ) -> PreparedTransport<WebSocketDriver<R>> {
        WebSocketDriver::prepare_with_security(roles, self, security, options)
    }
}

impl fmt::Debug for BrowserConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BrowserConnection")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}
