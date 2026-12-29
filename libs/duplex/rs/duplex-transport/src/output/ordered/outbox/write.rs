mod raw;
mod target;

use std::cell::RefCell;

pub use raw::RawBatchWriter;
pub use target::FrameTarget;
use typecast_binary::BinaryWriter;

use super::super::OrderedStorage;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::frame::{OutboxEncoder, Route, StreamItem};

#[derive(Clone, Copy)]
enum EncodeOutcome {
    Frame(usize),
    StreamItem(StreamItem),
}

// A codec can send again or disconnect. Move the buffer out for the call so neither
// a storage borrow nor a reference into the outbox vector survives it.
pub(in crate::output) struct FrameWrite<'a> {
    storage: &'a RefCell<OrderedStorage>,
    index: usize,
    writer: Option<Box<BinaryWriter>>,
    start: usize,
}

impl<'a> FrameWrite<'a> {
    #[inline]
    pub(in crate::output) fn try_write(
        storage: &'a RefCell<OrderedStorage>,
        target: FrameTarget,
        queued_bytes: Option<usize>,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
        can_commit: impl FnOnce() -> Result<Option<usize>, Error>,
    ) -> Result<Option<usize>, Error> {
        let mut frame = Self::begin(storage, target.route, queued_bytes)?;
        let Some(outcome) = frame.encode(target.minor, target.limit, write)? else {
            return Ok(None);
        };

        let queued_bytes = can_commit()?;
        let pending = frame.commit(target, outcome, queued_bytes)?;

        // Commit took ownership of `writer`; skip the drop check on the happy path.
        std::mem::forget(frame);

        Ok(Some(pending))
    }

    #[inline]
    fn begin(
        storage: &'a RefCell<OrderedStorage>,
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

    #[inline]
    fn encode(
        &mut self,
        minor: u16,
        limit: usize,
        write: impl FnOnce(&mut OutboxEncoder<'_>) -> Result<(), Error>,
    ) -> Result<Option<EncodeOutcome>, Error> {
        let writer = self.writer.as_deref_mut().unwrap();
        let mut frames = OutboxEncoder::new(writer, minor, limit);
        let result = write(&mut frames);
        let stream_item = frames.stream_item();
        let last = frames.last_frame_start();

        if stream_item.is_none() && writer.len() - self.start > limit {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        result?;

        if let Some(item) = stream_item {
            return Ok(Some(EncodeOutcome::StreamItem(item)));
        }

        Ok(last.map(EncodeOutcome::Frame))
    }

    #[inline]
    fn commit(
        &mut self,
        target: FrameTarget,
        outcome: EncodeOutcome,
        queued_bytes: Option<usize>,
    ) -> Result<usize, Error> {
        let mut storage = self.storage.borrow_mut();

        if queued_bytes.is_some_and(|bytes| !storage.has_capacity(bytes)) {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let writer = self.writer.take().unwrap();

        match outcome {
            EncodeOutcome::Frame(last) => storage.finish_frame(
                self.index,
                target.route.connection,
                target.bundle,
                writer,
                self.start,
                last,
            ),
            EncodeOutcome::StreamItem(item) => storage.finish_stream_item(
                self.index,
                target.route.connection,
                target.bundle,
                writer,
                self.start,
                target.limit,
                item,
            ),
        }

        Ok(storage.pending_bytes())
    }

    #[cold]
    #[inline(never)]
    fn abort(&mut self, writer: Box<BinaryWriter>) {
        self.storage
            .borrow_mut()
            .abort_frame(self.index, writer, self.start);
    }
}

impl Drop for FrameWrite<'_> {
    #[inline]
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            self.abort(writer);
        }
    }
}
