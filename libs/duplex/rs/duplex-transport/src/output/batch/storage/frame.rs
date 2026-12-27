use duplex_strategy::Bundle;
use typecast_binary::BinaryWriter;

use super::BatchStorage;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::frame::{FrameEncoder, Route};
use crate::output::batch::outbox::Outbox;

impl BatchStorage {
    pub(in crate::output) fn is_encoding(&self) -> bool {
        self.encoder_depth > 0
    }

    pub(in crate::output::batch) fn begin_frame(
        &mut self,
        route: Route,
    ) -> (usize, Box<BinaryWriter>) {
        let index = self.resolve_outbox(route.from, route.channel);

        self.encoder_depth += 1;

        (index, self.outboxes[index].take_writer())
    }

    pub(in crate::output::batch) fn restore_frame(
        &mut self,
        index: usize,
        writer: Box<BinaryWriter>,
        start: usize,
    ) {
        self.encoder_depth -= 1;
        // A disconnect during encoding clears all outboxes.
        if let Some(outbox) = self.outboxes.get_mut(index) {
            outbox.restore_frame(writer, start);
        }
    }

    /// Record the outer frame's offsets before restoring the buffer, which inserts any nested writes.
    #[inline]
    pub(in crate::output::batch) fn finish_frame(
        &mut self,
        index: usize,
        route: Route,
        bundle: Bundle,
        writer: Box<BinaryWriter>,
        start: usize,
        last: usize,
    ) {
        self.encoder_depth -= 1;
        self.commit_frame(index, route, bundle, writer.len() - start, last - start)
            .restore_frame(writer, start);
    }

    #[inline]
    fn commit_frame(
        &mut self,
        index: usize,
        route: Route,
        bundle: Bundle,
        length: usize,
        last: usize,
    ) -> &mut Outbox {
        let outbox = &mut self.outboxes[index];

        if !outbox.is_ready() {
            outbox.set_ready(true);
            Self::add_ready(&mut self.ready, index);
        }

        outbox.append_frame(route.connection, bundle, length, last);
        self.pending_bytes += length;

        outbox
    }

    pub(in crate::output) fn encode(
        &mut self,
        route: Route,
        bundle: Bundle,
        minor: u16,
        max_frame: usize,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<bool, Error> {
        let index = self.resolve_outbox(route.from, route.channel);
        let writer = self.outboxes[index].frames_mut();
        let start = writer.len();
        let mut frames = FrameEncoder::new(writer, minor);
        let outcome = write(&mut frames);
        let last = frames.last_frame_start();
        let length = writer.len() - start;

        if length > max_frame {
            writer.truncate(start);

            return Err(Error::Rejection(ErrorCode::Overload));
        }

        if let (Ok(()), Some(last)) = (&outcome, last) {
            self.commit_frame(index, route, bundle, length, last - start);

            Ok(true)
        } else {
            writer.truncate(start);

            outcome.map(|()| false)
        }
    }
}
