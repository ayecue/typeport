#[cfg(feature = "security")]
use duplex_transport::Security;
use duplex_transport::{Driver, PreparedTransport, Transport, TransportOptions};

/// Settings of one transport, applied when it is prepared.
#[derive(Default)]
pub struct TransportSetup {
    options: TransportOptions,
    #[cfg(feature = "security")]
    security: Option<Security>,
}

impl TransportSetup {
    #[must_use]
    pub fn new(options: TransportOptions) -> Self {
        Self {
            options,
            #[cfg(feature = "security")]
            security: None,
        }
    }

    #[cfg(feature = "security")]
    #[must_use]
    pub fn with_security(mut self, security: Security) -> Self {
        self.security = Some(security);

        self
    }

    pub fn prepare<D: Driver>(self, driver: D) -> PreparedTransport<D> {
        #[cfg(feature = "security")]
        if let Some(security) = self.security {
            return Transport::prepare_with_security(driver, security, self.options);
        }

        Transport::prepare(driver, self.options)
    }
}

impl From<TransportOptions> for TransportSetup {
    fn from(options: TransportOptions) -> Self {
        Self::new(options)
    }
}
