use super::TransportWriter;
use crate::definition::{ErrorCode, Role};
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::OutboxEncoder;
use crate::keys::EndpointId;
use crate::output::FramePermit;
use crate::output::ordered::{FrameTarget, FrameWrite, RawBatchWriter};

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn is_encoding(&self) -> bool {
        self.storage.borrow().is_encoding()
    }

    pub(crate) fn write(
        &self,
        driver: &D,
        target: FrameTarget,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<(), Error>,
    ) -> Result<bool, Error> {
        if self.capacity.is_blocked_for_write() {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let queued_bytes = driver.queued_bytes();

        if self.capacity.is_blocked_for_write() {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        self.encode_frame(target, Some(queued_bytes), write, || {
            let queued_bytes = driver.queued_bytes();

            can_commit()?;
            if self.capacity.is_blocked_for_write() {
                return Err(Error::Rejection(ErrorCode::Overload));
            }

            Ok(Some(queued_bytes))
        })
    }

    pub(crate) fn reserve_frame(&self) -> FramePermit<'_> {
        self.capacity.reserve_frame()
    }

    pub(crate) fn write_reserved(
        &self,
        target: FrameTarget,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
    ) -> Result<bool, Error> {
        self.encode_frame(target, None, write, || Ok(None))
    }

    fn encode_frame(
        &self,
        target: FrameTarget,
        queued_bytes: Option<usize>,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<Option<usize>, Error>,
    ) -> Result<bool, Error> {
        let Some(total) =
            FrameWrite::try_write(&self.storage, target, queued_bytes, write, can_commit)?
        else {
            return Ok(false);
        };

        self.delivery.record_write();
        self.capacity.consume_turn();

        Ok(self.flush.should_flush_now(total))
    }

    pub(crate) fn forward_raw(
        &self,
        endpoint: EndpointId,
        role: Role,
        channel: u32,
        write: impl FnOnce(&mut RawBatchWriter<'_>) -> Result<bool, Error>,
    ) -> Result<(bool, bool), Error> {
        let (has_output, full) = {
            let mut outboxes = self.storage.borrow_mut();
            let mut writer = RawBatchWriter::new(&mut outboxes);
            let has_slices = write(&mut writer)?;
            let full = self.flush.should_flush_now(outboxes.pending_bytes());

            (has_slices, full)
        };

        if has_output {
            self.delivery.record_write();
            self.capacity.consume_turn();
            self.submission.register_receipt(endpoint, role, channel);
        }

        Ok((has_output, full))
    }
}
