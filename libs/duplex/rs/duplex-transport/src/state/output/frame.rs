use crate::definition::Role;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::OutboxEncoder;
use crate::keys::EndpointId;
use crate::output::{FramePermit, FrameTarget, RawBatchWriter};
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn reserve_frame(&self) -> FramePermit<'_> {
        self.writer.reserve_frame()
    }

    pub(crate) fn write_reserved<T>(
        &self,
        permit: FramePermit<'_>,
        target: FrameTarget,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        on_commit: impl FnOnce() -> T,
    ) -> Result<T, Error> {
        self.check_output()?;

        let full = self.writer.write_reserved(target, |frames| {
            write(frames)?;
            if let Some(reason) = self.reason() {
                return Err(Error::ChannelEnd(reason));
            }

            Ok(())
        })?;

        drop(permit);

        Ok(self.finish_write(full, on_commit))
    }

    pub(crate) fn try_write(
        &self,
        target: FrameTarget,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<(), Error>,
        on_commit: impl FnOnce(),
    ) -> Result<(), Error> {
        self.check_output()?;

        let full = self.writer.write(&self.driver, target, write, || {
            if let Some(reason) = self.reason() {
                return Err(Error::ChannelEnd(reason));
            }

            can_commit()
        })?;

        self.finish_write(full, on_commit);

        Ok(())
    }

    fn finish_write<T>(&self, full: bool, on_commit: impl FnOnce() -> T) -> T {
        // A driver may deliver the peer's reply inside submit.
        let commit_result = on_commit();

        if full {
            self.flush();
        } else {
            self.defer_flush();
        }

        commit_result
    }

    pub(crate) fn forward_raw(
        &self,
        endpoint: EndpointId,
        role: Role,
        channel: u32,
        write: impl FnOnce(&mut RawBatchWriter<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        self.check_output()?;

        let (has_output, full) = self.writer.forward_raw(endpoint, role, channel, write)?;

        if has_output {
            if full {
                self.flush();
            } else {
                self.defer_flush();
            }
        } else {
            self.track_write(endpoint, role, channel);
        }

        Ok(())
    }
}
