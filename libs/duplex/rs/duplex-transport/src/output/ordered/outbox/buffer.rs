use std::collections::VecDeque;

use duplex_core::ConnectionId;
use duplex_strategy::Bundle;
use typecast_binary::{BinaryWriter, Varuint};

use crate::definition::Role;
use crate::frame::{MAX_PACKED_FRAME_BYTES, Route, StreamPack};
use crate::output::ordered::slice::{PlannedSlice, Run};

pub(in crate::output::ordered) const RESERVED_HEADER_BYTES: usize = 16;

/// Temporary staging buffer that collects consecutive stream item payloads (`[len][body]...`)
/// for one `(connection, bundle, kind, id)` and writes one complete frame into `Outbox.frames`
/// once a different frame arrives, the pack reaches capacity, or the outbox flushes.
#[derive(Default)]
struct StreamBuffer {
    bytes: BinaryWriter,
    connection: Option<ConnectionId>,
    bundle: Bundle,
    kind: u8,
    id: u32,
    count: u16,
    first_body_offset: u8,
}

impl StreamBuffer {
    #[inline]
    fn is_empty(&self) -> bool {
        self.count == 0
    }

    #[inline]
    fn len(&self) -> usize {
        self.bytes.len()
    }

    #[inline]
    fn can_append(
        &self,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        kind: u8,
        id: u32,
        body_len: usize,
        pack_cap: usize,
    ) -> bool {
        if self.count == 0 {
            return true;
        }

        if self.connection != connection
            || self.bundle != bundle
            || self.kind != kind
            || self.id != id
            || self.count == u16::MAX
        {
            return false;
        }

        let item_bytes = Varuint::measure(body_len as u64) + body_len;

        StreamPack::bulk_frame_len(id, self.bytes.len() + item_bytes) <= pack_cap
    }

    #[inline]
    fn append(
        &mut self,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        kind: u8,
        id: u32,
        body: &[u8],
    ) -> usize {
        let before = self.bytes.len();

        if self.count == 0 {
            self.connection = connection;
            self.bundle = bundle;
            self.kind = kind;
            self.id = id;
            self.bytes.write_length(body.len()).expect("item body fits");
            self.first_body_offset =
                u8::try_from(self.bytes.len()).expect("length varuint fits u8");
            self.bytes.write_raw(body);
            self.count = 1;

            return self.bytes.len();
        }

        if body.len() < 128 {
            self.bytes.write_byte(body.len().to_le_bytes()[0]);
        } else {
            self.bytes.write_length(body.len()).expect("item body fits");
        }

        self.bytes.write_raw(body);
        self.count += 1;

        self.bytes.len() - before
    }

    #[inline]
    fn write_frame_to(
        &mut self,
        writer: &mut BinaryWriter,
    ) -> Option<(Option<ConnectionId>, Bundle, usize, isize)> {
        if self.count == 0 {
            return None;
        }

        let start = writer.len();
        let old_staged = self.bytes.len();

        if self.count == 1 {
            let body = &self.bytes.as_slice()[usize::from(self.first_body_offset)..];
            let payload_len = Varuint::measure(u64::from(self.id)) + body.len();

            writer.write_byte(self.kind);
            writer
                .write_length(payload_len)
                .expect("stream item frame fits");
            writer.write_u32(self.id);
            writer.write_raw(body);
        } else {
            let items = self.bytes.as_slice();
            let payload_len = Varuint::measure(u64::from(self.id)) + 2 + items.len();

            writer.write_byte(StreamPack::bulk_frame_kind(self.kind));
            writer
                .write_length(payload_len)
                .expect("packed stream frame fits");
            writer.write_u32(self.id);
            writer.write_raw(&self.count.to_le_bytes());
            writer.write_raw(items);
        }

        let frame_len = writer.len() - start;
        let delta = frame_len.cast_signed() - old_staged.cast_signed();
        let connection = self.connection;
        let bundle = self.bundle;

        self.bytes.clear();
        self.count = 0;

        Some((connection, bundle, frame_len, delta))
    }
}

pub(in crate::output::ordered) struct Outbox {
    from: Role,
    channel: u32,
    head: usize,
    // The encoder takes ownership during codec calls. Only nested writes need a second buffer.
    frames: Option<Box<BinaryWriter>>,
    pub(super) unsent_start: usize,
    pub(super) ordered_offset: u64,
    // A selected prefix must finish first, but sending it cannot advance an ordered boundary.
    pub(super) delivery_bytes: usize,
    pub(super) next_fragment_start: Option<usize>,
    pub(super) runs: VecDeque<Run<ConnectionId>>,
    stream: StreamBuffer,
    ready: bool,
}

impl Outbox {
    pub(in crate::output::ordered) fn new(
        from: Role,
        channel: u32,
        reserved_header: usize,
    ) -> Self {
        let head = reserved_header + RESERVED_HEADER_BYTES;
        let mut frames = Box::new(BinaryWriter::new());

        frames.pad(head);

        Self {
            from,
            channel,
            head,
            frames: Some(frames),
            unsent_start: head,
            ordered_offset: 0,
            delivery_bytes: 0,
            next_fragment_start: None,
            runs: VecDeque::new(),
            stream: StreamBuffer::default(),
            ready: false,
        }
    }

    #[inline]
    pub(in crate::output::ordered) fn direct_slice(
        &self,
        outbox: usize,
        max_bytes: usize,
    ) -> Option<PlannedSlice<ConnectionId>> {
        if self.runs.len() != 1 || self.next_fragment_start.is_some() {
            return None;
        }

        let run = self.runs.front()?;

        if run.end - self.unsent_start > max_bytes {
            return None;
        }

        Some(PlannedSlice::create_frames(
            outbox,
            run.connection,
            self.unsent_start,
            run.end,
            run.last,
        ))
    }

    #[inline]
    pub(in crate::output::ordered) fn has_nested_writer(&self) -> bool {
        self.frames.is_some()
    }

    #[inline]
    pub(in crate::output::ordered) fn has_staged_stream(&self) -> bool {
        !self.stream.is_empty()
    }

    /// Flushes any staged stream items into `self.frames_mut()` as one complete frame.
    /// Returns the signed change in `pending_bytes` (header bytes minus prior staged length).
    #[inline]
    pub(in crate::output::ordered) fn flush_stream(&mut self) -> isize {
        if self.stream.is_empty() {
            return 0;
        }

        let writer = self.frames.get_or_insert_default();
        let Some((connection, bundle, frame_len, delta)) = self.stream.write_frame_to(writer)
        else {
            return 0;
        };

        self.append_frame(connection, bundle, frame_len, 0);

        delta
    }

    /// Flushes staged stream items directly ahead of an already-encoded outer frame at `start..`
    /// in `writer`. Used when a non-stream frame commits while stream items are staged.
    #[cold]
    #[inline(never)]
    pub(in crate::output::ordered) fn flush_stream_before(
        &mut self,
        writer: &mut BinaryWriter,
        start: usize,
    ) -> isize {
        let Some((connection, bundle, frame_len, delta)) = self.stream.write_frame_to(writer)
        else {
            return 0;
        };

        writer.bytes_mut()[start..].rotate_right(frame_len);
        self.append_frame(connection, bundle, frame_len, 0);

        delta
    }

    /// Stages one encoded stream item body (currently at `writer[start..start + body_len]`) into
    /// `self.stream`, flushing any prior incompatible or full pack first, then restores `writer`.
    /// Returns the signed change in `pending_bytes`.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "internal stream-item staging path avoids extra intermediate structs"
    )]
    pub(in crate::output::ordered) fn stage_stream_item(
        &mut self,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        mut writer: Box<BinaryWriter>,
        start: usize,
        max_frame: usize,
        kind: u8,
        id: u32,
        body_len: usize,
    ) -> isize {
        let pack_cap = max_frame.min(MAX_PACKED_FRAME_BYTES);
        let mut delta = 0isize;

        if self.has_nested_writer() {
            // A nested write ran during encode; flush any staged items into the inner writer,
            // splice all nested frames ahead of `start`, then stage this item after them.
            delta += self.flush_stream();

            let body = writer.as_slice()[start..start + body_len].to_vec();

            writer.truncate(start);
            self.restore_frame(writer, start);
            delta += self
                .stream
                .append(connection, bundle, kind, id, &body)
                .cast_signed();

            return delta;
        }

        if !self
            .stream
            .can_append(connection, bundle, kind, id, body_len, pack_cap)
        {
            delta += self.flush_stream_before(&mut writer, start);

            let shifted_start = writer.len() - body_len;
            let added = self.stream.append(
                connection,
                bundle,
                kind,
                id,
                &writer.as_slice()[shifted_start..],
            );

            writer.truncate(shifted_start);
            self.frames = Some(writer);

            return delta + added.cast_signed();
        }

        let added = self.stream.append(
            connection,
            bundle,
            kind,
            id,
            &writer.as_slice()[start..start + body_len],
        );

        writer.truncate(start);
        self.frames = Some(writer);

        delta + added.cast_signed()
    }

    pub(in crate::output::ordered) fn create_route(
        &self,
        connection: Option<ConnectionId>,
    ) -> Route {
        Route {
            from: self.from,
            channel: self.channel,
            connection,
        }
    }

    pub(in crate::output::ordered) fn frames(&self) -> &BinaryWriter {
        self.frames.as_deref().expect("encoding ends before flush")
    }

    #[inline]
    pub(in crate::output::ordered) fn frames_mut(&mut self) -> &mut BinaryWriter {
        self.frames.get_or_insert_default()
    }

    #[inline]
    pub(in crate::output::ordered) fn is_ready(&self) -> bool {
        self.ready
    }

    #[inline]
    pub(in crate::output::ordered) fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
    }

    pub(in crate::output::ordered) fn has_runs(&self) -> bool {
        !self.runs.is_empty() || !self.stream.is_empty()
    }

    pub(in crate::output::ordered) fn front_bundle(&self) -> Option<Bundle> {
        self.runs.front().map(|run| run.bundle)
    }

    pub(in crate::output::ordered) fn single_bundle(&self) -> Option<Bundle> {
        let bundle = self.runs.front()?.bundle;

        self.runs
            .iter()
            .all(|run| run.bundle == bundle)
            .then_some(bundle)
    }

    pub(in crate::output::ordered) fn visit_bundles(&self, visit: &mut dyn FnMut(Bundle) -> bool) {
        for run in &self.runs {
            if !visit(run.bundle) {
                break;
            }
        }
    }

    pub(in crate::output::ordered) fn pending_bytes(&self) -> usize {
        self.runs
            .back()
            .map_or(0, |run| run.end - self.unsent_start)
            + self.stream.len()
    }

    pub(in crate::output::ordered) fn progress(&self) -> (u64, usize, bool) {
        let end = self.runs.back().map_or(self.unsent_start, |run| run.end);

        (
            self.ordered_offset,
            end - self.unsent_start - self.delivery_bytes + self.stream.len(),
            self.next_fragment_start.is_some() || self.delivery_bytes != 0,
        )
    }

    #[inline]
    pub(in crate::output::ordered) fn append(
        &mut self,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        end: usize,
        last: usize,
    ) {
        match self.runs.back_mut() {
            Some(run) if run.connection == connection && run.bundle == bundle => {
                run.end = end;
                run.last = last;
            }
            _ => self.push_run(Run {
                connection,
                bundle,
                end,
                last,
            }),
        }
    }

    #[cold]
    fn push_run(&mut self, run: Run<ConnectionId>) {
        self.runs.push_back(run);
    }

    #[inline]
    pub(in crate::output::ordered) fn append_frame(
        &mut self,
        connection: Option<ConnectionId>,
        bundle: Bundle,
        length: usize,
        last: usize,
    ) {
        // A nested send commits first, while the outer encoder still owns the prefix.
        let start = self.runs.back().map_or(self.unsent_start, |run| run.end);

        self.append(connection, bundle, start + length, start + last);
    }

    #[inline]
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "reuse the same allocation across frames, moving only the pointer"
    )]
    pub(in crate::output::ordered) fn take_writer(&mut self) -> Box<BinaryWriter> {
        self.frames.take().unwrap_or_else(Self::new_inner_writer)
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "matches the reusable frame buffer"
    )]
    fn new_inner_writer() -> Box<BinaryWriter> {
        Box::default()
    }

    #[inline]
    pub(in crate::output::ordered) fn restore_frame(
        &mut self,
        writer: Box<BinaryWriter>,
        start: usize,
    ) {
        if let Some(inner_writer) = self.frames.replace(writer) {
            self.insert_inner_frames(start, inner_writer.as_slice());
        }
    }

    #[cold]
    #[inline(never)]
    fn insert_inner_frames(&mut self, start: usize, bytes: &[u8]) {
        let writer = self.frames_mut();

        writer.write_raw(bytes);
        writer.bytes_mut()[start..].rotate_right(bytes.len());
    }

    pub(in crate::output::ordered) fn prepend_delivery(
        &mut self,
        route: Route,
        bundle: Bundle,
        frames: Vec<Box<[u8]>>,
    ) -> usize {
        debug_assert!(self.stream.is_empty());
        debug_assert!(self.next_fragment_start.is_none());
        debug_assert_eq!(self.delivery_bytes, 0);

        let last_length = frames
            .last()
            .expect("a selection has at least one frame")
            .len();
        let start = self.unsent_start;
        let writer = self.frames_mut();
        let original_end = writer.len();

        for frame in frames {
            writer.write_raw(&frame);
        }

        let length = writer.len() - original_end;

        // A strategy can write ordered output after selecting several frames.
        // Move the entire selection ahead of that write in one rotation.
        if original_end != start {
            writer.bytes_mut()[start..].rotate_right(length);
            for run in &mut self.runs {
                run.end += length;
                run.last += length;
            }
        }

        self.delivery_bytes = length;
        self.runs.push_front(Run {
            connection: route.connection,
            bundle,
            end: start + length,
            last: start + length - last_length,
        });

        length
    }

    pub(in crate::output::ordered) fn compact(&mut self) {
        debug_assert!(self.stream.is_empty());

        if self.runs.is_empty() {
            let head = self.head;
            let frames = self.frames_mut();

            frames.clear();
            frames.pad(head);
            self.unsent_start = self.head;
            self.next_fragment_start = None;
        } else if self.unsent_start >= 64 * 1024 && self.unsent_start * 2 >= self.frames().len() {
            let trim_len = self.unsent_start - self.head;

            self.frames_mut().remove_front(trim_len);
            for run in &mut self.runs {
                run.end -= trim_len;
                run.last -= trim_len;
            }

            if let Some(fragment_start) = &mut self.next_fragment_start {
                *fragment_start -= trim_len;
            }

            self.unsent_start = self.head;
        }
    }

    pub(in crate::output::ordered) fn covers_unsent_frames(
        &self,
        slice: &PlannedSlice<ConnectionId>,
    ) -> bool {
        slice.start == self.unsent_start
            && slice.end == self.frames().len()
            && self.next_fragment_start.is_none()
    }
}

#[cfg(test)]
#[path = "tests/buffer.rs"]
mod tests;
