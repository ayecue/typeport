mod raw;
mod target;

use std::cell::RefCell;

use duplex_strategy::Bundle;
pub use raw::RawBatchWriter;
pub use target::FrameTarget;
use typecast_binary::BinaryWriter;

use super::super::BatchStorage;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::frame::{FrameEncoder, Route};

// A codec can send again or disconnect. Move the buffer out for the call so neither
// a storage borrow nor a reference into the outbox vector survives it.
pub(in crate::output) struct FrameWrite<'a> {
    storage: &'a RefCell<BatchStorage>,
    index: usize,
    writer: Option<Box<BinaryWriter>>,
    start: usize,
}

impl<'a> FrameWrite<'a> {
    pub(in crate::output) fn try_write(
        storage: &'a RefCell<BatchStorage>,
        target: FrameTarget,
        queued_bytes: Option<usize>,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<Option<usize>, Error>,
    ) -> Result<Option<usize>, Error> {
        let mut frame = Self::begin(storage, target.route, queued_bytes)?;
        let Some(last) = frame.encode(target.minor, target.limit, write)? else {
            return Ok(None);
        };

        let queued_bytes = can_commit()?;

        frame
            .commit(target.route, target.bundle, last, queued_bytes)
            .map(Some)
    }

    #[inline]
    fn begin(
        storage: &'a RefCell<BatchStorage>,
        route: Route,
        queued_bytes: Option<usize>,
    ) -> Result<Self, Error> {
        let (index, writer) = {
            let mut batch = storage.borrow_mut();

            if queued_bytes.is_some_and(|bytes| !batch.has_capacity(bytes)) {
                return Err(Error::Rejection(ErrorCode::Overload));
            }

            batch.begin_frame(route)
        };

        Ok(Self {
            storage,
            index,
            start: writer.len(),
            writer: Some(writer),
        })
    }

    fn encode(
        &mut self,
        minor: u16,
        limit: usize,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<Option<usize>, Error> {
        let writer = self.writer.as_deref_mut().unwrap();
        let mut frames = FrameEncoder::new(writer, minor);

        frames.set_frame_limit(limit);

        let result = write(&mut frames);
        let last = frames.last_frame_start();

        if writer.len() - self.start > limit {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        result?;

        Ok(last)
    }

    #[inline]
    fn commit(
        &mut self,
        route: Route,
        bundle: Bundle,
        last: usize,
        queued_bytes: Option<usize>,
    ) -> Result<usize, Error> {
        let mut storage = self.storage.borrow_mut();

        if queued_bytes.is_some_and(|bytes| !storage.has_capacity(bytes)) {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let writer = self.writer.take().unwrap();

        storage.commit_frame(
            self.index,
            route,
            bundle,
            writer.len() - self.start,
            last - self.start,
        );
        storage.restore_frame(self.index, writer, self.start);

        Ok(storage.pending_bytes())
    }
}

impl Drop for FrameWrite<'_> {
    #[inline]
    fn drop(&mut self) {
        let Some(mut writer) = self.writer.take() else {
            return;
        };

        writer.truncate(self.start);
        self.storage
            .borrow_mut()
            .restore_frame(self.index, writer, self.start);
    }
}
