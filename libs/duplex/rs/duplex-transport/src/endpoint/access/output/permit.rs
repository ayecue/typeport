use super::FrameSettings;
use crate::endpoint::EndpointTransport;
use crate::frame::OutboxEncoder;
use crate::output::FramePermit;
use crate::{Driver, Error};

/// A single write admitted before removing a queue head or preparing a control.
/// Release the reservation before publishing the commit, which may send again.
#[must_use]
pub struct WritePermit<'a, D: Driver> {
    pub(super) endpoint: &'a EndpointTransport<D>,
    permit: FramePermit<'a>,
}

impl<'a, D: Driver> WritePermit<'a, D> {
    pub(super) fn new(endpoint: &'a EndpointTransport<D>) -> Self {
        Self {
            endpoint,
            permit: endpoint.state().reserve_frame(),
        }
    }

    pub fn write<T>(
        self,
        settings: FrameSettings,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        on_commit: impl FnOnce() -> T,
    ) -> Result<T, Error> {
        let endpoint = self.endpoint;

        endpoint.check_registration()?;

        endpoint.state().write_reserved(
            self.permit,
            settings.into_target(endpoint),
            |frames| {
                write(frames)?;

                endpoint.check_registration()
            },
            on_commit,
        )
    }
}
