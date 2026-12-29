use duplex_core::ConnectionId;
use typecast_binary::BinaryWriter;

use super::OrderedStorage;
use crate::RecordCapacity;
use crate::error::Error;
use crate::frame::{BatchWriter, CORE_MAJOR, LAST_FRAME};
use crate::output::ordered::outbox::RESERVED_HEADER_BYTES;
use crate::output::ordered::slice::{PlannedSlice, SliceContent};

impl OrderedStorage {
    pub(in crate::output::ordered) fn commit_slices(
        &mut self,
        slices: &[PlannedSlice<ConnectionId>],
        writer: &mut BinaryWriter,
        capacity: Option<RecordCapacity>,
    ) -> Result<Option<usize>, Error> {
        // Alias announcements and fragment offsets become visible together.
        let checkpoint = self.aliases.checkpoint();
        let Some(start) = self.write_batch(slices, writer, capacity)? else {
            self.aliases.restore(checkpoint);

            return Ok(None);
        };

        for slice in slices {
            self.pending_bytes -= slice.end - slice.start;

            let outbox = &mut self.outboxes[slice.outbox];

            match slice.content {
                SliceContent::Frames { .. } => outbox.take(slice.end),
                SliceContent::Fragment { ends_frame, .. } => {
                    outbox.commit_fragment(slice.end, ends_frame);
                }
            }
        }

        for slice in slices {
            self.outboxes[slice.outbox].compact();
        }

        self.aliases.reclaim_aliases();

        Ok(Some(start))
    }

    fn write_batch(
        &mut self,
        slices: &[PlannedSlice<ConnectionId>],
        writer: &mut BinaryWriter,
        capacity: Option<RecordCapacity>,
    ) -> Result<Option<usize>, Error> {
        if let [slice] = slices
            && let SliceContent::Frames { last } = slice.content
            && self.outboxes[slice.outbox].covers_unsent_frames(slice)
        {
            return self.write_in_place(slice, last, writer, capacity);
        }

        let count = u32::try_from(slices.len()).expect("fewer than 2^32 slices");

        if writer.bytes_mut().capacity() == 0 {
            let payload: usize = slices.iter().map(|slice| slice.end - slice.start).sum();

            writer
                .bytes_mut()
                .reserve(self.reserved_header + payload + RESERVED_HEADER_BYTES * slices.len());
        }

        let mut batch =
            BatchWriter::with_reserved_header(writer, self.reserved_header, CORE_MAJOR, count)?;

        for slice in slices {
            let outbox = &self.outboxes[slice.outbox];
            let key = self
                .aliases
                .assign_key(outbox.create_route(slice.connection));
            let frames = &outbox.frames().as_slice()[slice.start..slice.end];

            match slice.content {
                SliceContent::Frames { last } => {
                    batch.write_slice(key, frames, last - slice.start)?;
                }
                SliceContent::Fragment { ends, skip, .. } => {
                    batch.write_fragment(key, &frames[skip..], ends)?;
                }
            }
        }

        let bytes = writer.len() - self.reserved_header;

        Ok((!capacity.is_some_and(|c| c.requires_wait(bytes))).then_some(self.reserved_header))
    }

    fn write_in_place(
        &mut self,
        slice: &PlannedSlice<ConnectionId>,
        last: usize,
        writer: &mut BinaryWriter,
        capacity: Option<RecordCapacity>,
    ) -> Result<Option<usize>, Error> {
        let outbox = &mut self.outboxes[slice.outbox];
        let key = self
            .aliases
            .assign_key(outbox.create_route(slice.connection));

        self.header.clear();
        BatchWriter::with_reserved_header(&mut self.header, 0, CORE_MAJOR, 1)?.write_key(key)?;

        let start = slice.start - self.header.len();

        debug_assert!(
            start >= self.reserved_header,
            "the reserved header room fits a batch's header and key"
        );

        let frames = outbox.frames_mut().bytes_mut();
        let length_bytes = BatchWriter::measure_length_header(&frames[last + 1..])?;

        if capacity.is_some_and(|c| c.requires_wait(slice.end - length_bytes - start)) {
            return Ok(None);
        }

        // The last frame omits its length. For a single frame, move the header
        // and tag into the gap so that the payload stays in place.
        let tag = frames[last] | LAST_FRAME;
        let start = if slice.start == last {
            frames[last + length_bytes] = tag;

            start + length_bytes
        } else {
            frames[last] = tag;
            frames.copy_within(last + 1 + length_bytes..slice.end, last + 1);
            frames.truncate(slice.end - length_bytes);

            start
        };

        frames[start..start + self.header.len()].copy_from_slice(self.header.as_slice());

        let spare = std::mem::take(writer.bytes_mut());

        *writer.bytes_mut() = std::mem::replace(frames, spare);

        Ok(Some(start))
    }
}

#[cfg(test)]
#[path = "tests/encoding.rs"]
mod tests;
