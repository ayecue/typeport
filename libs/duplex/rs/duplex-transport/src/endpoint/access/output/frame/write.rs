use super::FrameSettings;
use crate::endpoint::EndpointTransport;
use crate::frame::OutboxEncoder;
use crate::{Driver, Error};

impl<D: Driver> EndpointTransport<D> {
    pub fn try_write(
        &self,
        settings: FrameSettings,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<(), Error>,
        on_commit: impl FnOnce(),
    ) -> Result<(), Error> {
        self.check_registration()?;

        self.state().try_write(
            settings.into_target(self),
            |frames| {
                self.check_registration()?;

                write(frames)
            },
            || {
                can_commit()?;

                self.check_registration()
            },
            on_commit,
        )
    }

    pub fn flush_all(&self) {
        if self.endpoint.id.get().is_some() {
            self.state().flush_all();
        }
    }

    pub fn request_prompt_flush(&self) {
        if self.reason().is_none() {
            self.state().request_prompt_flush();
        }
    }

    pub fn wake_drains(&self) {
        self.state().wake_drains();
    }
}
