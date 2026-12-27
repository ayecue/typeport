use duplex_transport::{Driver, PreparedTransport, Transport, TransportOptions};

/// One security session and one set of transport options per physical stream.
#[derive(Default)]
pub struct StreamOptions {
    transport: TransportOptions,
    #[cfg(feature = "security")]
    security: Option<duplex_transport::Security>,
}

impl From<TransportOptions> for StreamOptions {
    fn from(transport: TransportOptions) -> Self {
        Self {
            transport,
            #[cfg(feature = "security")]
            security: None,
        }
    }
}

impl StreamOptions {
    #[cfg(feature = "security")]
    #[must_use]
    pub fn with_security(mut self, security: duplex_transport::Security) -> Self {
        self.security = Some(security);

        self
    }

    pub(crate) fn prepare<D: Driver>(self, driver: D) -> PreparedTransport<D> {
        #[cfg(feature = "security")]
        if let Some(security) = self.security {
            return Transport::prepare_with_security(driver, security, self.transport);
        }

        Transport::prepare(driver, self.transport)
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
