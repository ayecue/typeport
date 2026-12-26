#[cfg(feature = "security")]
use crate::Security;
use crate::{Driver, ErrorCode, Transport, WeakTransport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("could not start transport: {0}")]
pub struct StartError(pub ErrorCode);

/// Dropping the owner before startup revokes every handle created during setup.
#[must_use]
pub struct PreparedTransport<D: Driver> {
    transport: Transport<D>,
    started: bool,
    #[cfg(feature = "security")]
    security: Option<Security>,
}

impl<D: Driver> PreparedTransport<D> {
    pub(crate) fn new(transport: Transport<D>) -> Self {
        Self {
            transport,
            started: false,
            #[cfg(feature = "security")]
            security: None,
        }
    }

    #[cfg(feature = "security")]
    pub(crate) fn configure_security(&mut self, security: Security) {
        self.transport.state().configure_security(&security);
        self.security = Some(security);
    }

    pub fn transport(&self) -> &Transport<D> {
        &self.transport
    }

    pub fn start(mut self) -> Result<Transport<D>, StartError> {
        let state = self.transport.state();

        if let Some(reason) = state.reason() {
            return Err(StartError(reason));
        }

        #[cfg(feature = "security")]
        if let Some(security) = self.security.take() {
            state.prepare_security(security)?;
        }

        let receiver: WeakTransport<D> = self.transport.downgrade();

        state.begin_start();
        if let Err(error) = state.driver().start(receiver) {
            state.end(error.0);
        }

        state.finish_start();
        if let Some(reason) = state.reason() {
            return Err(StartError(reason));
        }

        self.started = true;

        Ok(self.transport.clone())
    }
}

impl<D: Driver> Drop for PreparedTransport<D> {
    fn drop(&mut self) {
        if !self.started && self.transport.end_reason().is_none() {
            self.transport.state().end(ErrorCode::ClosedChannel);
        }
    }
}
