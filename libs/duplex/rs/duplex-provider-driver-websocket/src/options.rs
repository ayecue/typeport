use duplex_transport_websocket::MessageLimits;

use crate::OriginPolicy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderOptions {
    pub path: String,
    pub origin: OriginPolicy,
    pub limits: MessageLimits,
    /// Counts connections from the start of their upgrade. Further ones are refused with status 503.
    pub max_connections: Option<usize>,
    pub nodelay: bool,
}

impl Default for ProviderOptions {
    fn default() -> Self {
        Self {
            path: "/duplex".to_owned(),
            origin: OriginPolicy::default(),
            limits: MessageLimits::default(),
            max_connections: None,
            nodelay: true,
        }
    }
}

impl ProviderOptions {
    #[must_use]
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();

        self
    }

    #[must_use]
    pub fn with_origin(mut self, origin: OriginPolicy) -> Self {
        self.origin = origin;

        self
    }

    #[must_use]
    pub fn with_limits(mut self, limits: MessageLimits) -> Self {
        self.limits = limits;

        self
    }

    #[must_use]
    pub fn with_max_connections(mut self, limit: usize) -> Self {
        self.max_connections = Some(limit);

        self
    }

    #[must_use]
    pub fn with_nodelay(mut self, nodelay: bool) -> Self {
        self.nodelay = nodelay;

        self
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
