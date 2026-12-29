use duplex_core::ConnectionId;
use duplex_strategy::Bundle;
use typecast_binary::BinaryWriter;

use super::OrderedStorage;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::frame::{FrameEncoder, Route, StreamItem};
use crate::output::ordered::outbox::Outbox;

impl OrderedStorage {
    pub(in crate::output) fn is_encoding(&self) -> bool {
        self.encoder_depth > 0
    }

    #[inline]
    fn adjust_pending(&mut self, delta: isize) {
        self.pending_bytes = self
            .pending_bytes
            .checked_add_signed(delta)
            .expect("pending bytes cannot underflow");
    }

    #[inline]
    pub(in crate::output::ordered) fn flush_stream(&mut self, index: usize) {
        let delta = self.outboxes[index].flush_stream();

        if delta != 0 {
            self.adjust_pending(delta);
        }
    }

    #[inline]
    pub(in crate::output) fn flush_ready_streams(&mut self) {
        if !self.has_staged_stream {
            return;
        }

        for index in 0..self.ready.len() {
            let outbox_index = self.ready[index];
            let delta = self.outboxes[outbox_index].flush_stream();

            if delta != 0 {
                self.adjust_pending(delta);
            }
        }

        self.has_staged_stream = false;
    }

    #[inline]
    pub(in crate::output::ordered) fn begin_frame(
        &mut self,
        route: Route,
    ) -> (usize, Box<BinaryWriter>) {
        let index = self.resolve_outbox(route.from, route.channel);

        self.encoder_depth += 1;

        (index, self.outboxes[index].take_writer())
    }

    pub(in crate::output::ordered) fn abort_frame(
        &mut self,
        index: usize,
        mut writer: Box<BinaryWriter>,
        start: usize,
    ) {
        self.encoder_depth -= 1;
        // A disconnect during encoding clears all outboxes.
        if let Some(outbox) = self.outboxes.get_mut(index) {
            writer.truncate(start);
            outbox.restore_frame(writer, start);
        }
    }

    /// Record the outer frame's offsets before restoring the buffer, which inserts any nested writes.
    #[inline]
    pub(in crate::output::ordered) fn finish_frame(
        &mut self,
        index: usize,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        mut writer: Box<BinaryWriter>,
        start: usize,
        last: usize,
    ) {
        self.encoder_depth -= 1;

        let frame_len = writer.len() - start;
        let last_rel = last - start;

        if self.has_staged_stream && self.outboxes[index].has_staged_stream() {
            let delta = if self.outboxes[index].has_nested_writer() {
                self.outboxes[index].flush_stream()
            } else {
                self.outboxes[index].flush_stream_before(&mut writer, start)
            };

            if delta != 0 {
                self.adjust_pending(delta);
            }
        }

        let outbox = self.commit_frame(index, connection, bundle, frame_len, last_rel);

        outbox.restore_frame(writer, start);
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "internal stream-item commit path passes route, buffer, and item metadata directly"
    )]
    pub(in crate::output::ordered) fn finish_stream_item(
        &mut self,
        index: usize,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        writer: Box<BinaryWriter>,
        start: usize,
        max_frame: usize,
        item: StreamItem,
    ) {
        self.encoder_depth -= 1;

        let delta = self.outboxes[index].stage_stream_item(
            connection,
            bundle,
            writer,
            start,
            max_frame,
            item.kind,
            item.id,
            item.body_len,
        );

        self.adjust_pending(delta);
        self.mark_ready(index);
        self.has_staged_stream = true;
    }

    #[inline]
    fn mark_ready(&mut self, index: usize) -> &mut Outbox {
        let outbox = &mut self.outboxes[index];

        if !outbox.is_ready() {
            outbox.set_ready(true);
            Self::add_ready(&mut self.ready, index);
        }

        outbox
    }

    #[inline]
    fn commit_frame(
        &mut self,
        index: usize,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        length: usize,
        last: usize,
    ) -> &mut Outbox {
        self.pending_bytes += length;

        let outbox = self.mark_ready(index);

        outbox.append_frame(connection, bundle, length, last);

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

        self.flush_stream(index);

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
            self.commit_frame(index, route.connection, bundle, length, last - start);

            Ok(true)
        } else {
            writer.truncate(start);

            outcome.map(|()| false)
        }
    }
}
