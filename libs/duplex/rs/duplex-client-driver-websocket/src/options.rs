#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

use duplex_transport_websocket::MessageLimits;
#[cfg(not(target_arch = "wasm32"))]
use tokio_rustls::rustls::ClientConfig;

use crate::ConnectError;

/// A valid `ws` or `wss` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebSocketEndpoint {
    url: String,
    host: String,
    port: u16,
    is_tls: bool,
}

impl WebSocketEndpoint {
    pub fn parse(url: &str) -> Result<Self, ConnectError> {
        if url.is_empty() || url.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
            return Err(ConnectError::InvalidUrl(url.to_owned()));
        }

        let Some((scheme, remainder)) = url.split_once("://") else {
            return Err(ConnectError::InvalidUrl(url.to_owned()));
        };

        let (is_tls, default_port) = if scheme.eq_ignore_ascii_case("ws") {
            (false, 80)
        } else if scheme.eq_ignore_ascii_case("wss") {
            (true, 443)
        } else {
            return Err(ConnectError::UnsupportedScheme(scheme.to_owned()));
        };

        let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
        let authority = &remainder[..authority_end];

        if authority.is_empty() || authority.contains('@') {
            return Err(ConnectError::InvalidUrl(url.to_owned()));
        }

        let (host, port) = Self::split_authority(authority, default_port)
            .ok_or_else(|| ConnectError::InvalidUrl(url.to_owned()))?;

        Ok(Self {
            url: url.to_owned(),
            host: host.to_owned(),
            port,
            is_tls,
        })
    }

    fn split_authority(authority: &str, default_port: u16) -> Option<(&str, u16)> {
        if let Some(remainder) = authority.strip_prefix('[') {
            let close = remainder.find(']')?;
            let host = &remainder[..close];

            if host.is_empty() {
                return None;
            }

            let suffix = &remainder[close + 1..];

            if suffix.is_empty() {
                return Some((host, default_port));
            }

            let port_str = suffix.strip_prefix(':')?;
            let port = port_str.parse::<u16>().ok()?;

            return Some((host, port));
        }

        match authority.rsplit_once(':') {
            Some((host, port_str)) => {
                if host.is_empty() || host.contains(':') {
                    return None;
                }

                let port = port_str.parse::<u16>().ok()?;

                Some((host, port))
            }
            None => Some((authority, default_port)),
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn is_tls(&self) -> bool {
        self.is_tls
    }
}

#[derive(Debug, Clone)]
pub struct ClientOptions {
    pub limits: MessageLimits,
    #[cfg(not(target_arch = "wasm32"))]
    pub headers: Vec<(String, String)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub tls: Option<Arc<ClientConfig>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub nodelay: bool,
}

#[cfg_attr(
    target_arch = "wasm32",
    expect(
        clippy::derivable_impls,
        reason = "native target defaults nodelay to true"
    )
)]
impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            limits: MessageLimits::default(),
            #[cfg(not(target_arch = "wasm32"))]
            headers: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            tls: None,
            #[cfg(not(target_arch = "wasm32"))]
            nodelay: true,
        }
    }
}

impl ClientOptions {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_limits(mut self, limits: MessageLimits) -> Self {
        self.limits = limits;

        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));

        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn with_tls(mut self, config: Arc<ClientConfig>) -> Self {
        self.tls = Some(config);

        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn with_nodelay(mut self, nodelay: bool) -> Self {
        self.nodelay = nodelay;

        self
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
