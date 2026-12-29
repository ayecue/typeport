use crate::web::bootstrap::error::{BootstrapError, InvalidBootstrap};
use crate::web::bootstrap::ports::{BootstrapPortTable, StartableTransport};

/// Running transports of one bootstrap. Dropping the scope ends all of them.
pub struct WorkerScope<H> {
    handles: H,
    _owners: Vec<Box<dyn StartableTransport>>,
}

impl<H> WorkerScope<H> {
    pub(in crate::web::bootstrap) fn open<E>(
        ports: Result<BootstrapPortTable, InvalidBootstrap>,
        configure: impl FnOnce(&mut BootstrapPortTable) -> Result<H, E>,
    ) -> Result<Self, BootstrapError<E>> {
        let mut ports = ports.map_err(BootstrapError::Invalid)?;
        let handles = configure(&mut ports).map_err(BootstrapError::Setup)?;

        if ports.has_main() {
            return Err(BootstrapError::UnclaimedMain);
        }

        if let Some(channel) = ports.first_channel() {
            return Err(BootstrapError::UnclaimedChannel(channel));
        }

        let mut owners = ports.into_owners();

        for owner in &mut owners {
            owner.start().map_err(BootstrapError::Start)?;
        }

        Ok(Self {
            handles,
            _owners: owners,
        })
    }

    /// The values returned by the setup callback.
    #[must_use]
    pub fn handles(&self) -> &H {
        &self.handles
    }
}
