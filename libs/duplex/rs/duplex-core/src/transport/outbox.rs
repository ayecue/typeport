use std::collections::VecDeque;
use std::collections::hash_map::Entry;

use rustc_hash::FxHashMap;
use typecast_binary::{BinaryReader, BinaryWriter};

use super::aliases::LocalAliasRegistry;
use crate::channel::Bundle;
use crate::connection_id::ConnectionId;
use crate::definition::{ErrorCode, FrameKind, Role};
use crate::error::Error;
use crate::frame::{BatchWriter, CORE_MAJOR, FrameEncoder, LAST_FRAME, Route};

const MAX_BATCH_BYTES: usize = 64 * 1024;
const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;
const MIN_FRAGMENT_BYTES: usize = 16 * 1024;
const RESERVED_HEADER_BYTES: usize = 16;

struct Run {
    connection: Option<ConnectionId>,
    bundle: Bundle,
    end: usize,
    last: usize,
}

struct Outbox {
    from: Role,
    channel: u32,
    head: usize,
    frames: BinaryWriter,
    unsent_start: usize,
    next_fragment_start: Option<usize>,
    runs: VecDeque<Run>,
    ready: bool,
}

impl Outbox {
    fn new(from: Role, channel: u32, reserved_header: usize) -> Self {
        let head = reserved_header + RESERVED_HEADER_BYTES;
        let mut frames = BinaryWriter::new();

        frames.pad(head);

        Self {
            from,
            channel,
            head,
            frames,
            unsent_start: head,
            next_fragment_start: None,
            runs: VecDeque::new(),
            ready: false,
        }
    }

    fn create_route(&self, connection: Option<ConnectionId>) -> Route {
        Route {
            from: self.from,
            channel: self.channel,
            connection,
        }
    }

    fn append(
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
            _ => self.runs.push_back(Run {
                connection,
                bundle,
                end,
                last,
            }),
        }
    }

    fn plan(&self, bundle: Bundle, share: usize, slices: &mut Vec<PlannedSlice>, outbox: usize) {
        let mut planner = Planner {
            frames: self.frames.as_slice(),
            outbox,
            share_left: share,
            fragment_size: share.max(MIN_FRAGMENT_BYTES),
            has_frames: false,
            slices,
        };
        let mut runs = self.runs.iter().take_while(|run| run.bundle == bundle);

        if let Some(fragment_start) = self.next_fragment_start {
            if let Some(run) = runs.next() {
                planner.plan_next_fragment(run, self.unsent_start, fragment_start);
            }

            return;
        }

        let mut start = self.unsent_start;

        for run in runs {
            if !planner.run(run, start) {
                return;
            }

            start = run.end;
        }
    }

    fn find_frame_end(frames: &[u8], at: usize, end: usize) -> Option<usize> {
        let mut reader = BinaryReader::new(&frames[at + 1..end]);
        let length = reader.read_length().ok()?;

        Some(at + 1 + reader.position() + length)
    }

    fn find_fragment_content(frames: &[u8], at: usize) -> Option<(usize, bool)> {
        if frames[at] & !LAST_FRAME != FrameKind::Fragment.byte() {
            return Some((at, true));
        }

        let mut reader = BinaryReader::new(&frames[at + 1..]);

        reader.read_length().ok()?;

        let ends_at = at + 1 + reader.position();

        Some((ends_at + 1, *frames.get(ends_at)? != 0))
    }

    fn commit_fragment(&mut self, to: usize, ends: bool) {
        if ends {
            self.next_fragment_start = None;
            self.take(to);
        } else {
            self.next_fragment_start = Some(to);
        }
    }

    fn take(&mut self, to: usize) {
        self.unsent_start = to;
        while self.runs.front().is_some_and(|run| run.end <= to) {
            self.runs.pop_front();
        }
    }

    fn compact(&mut self) {
        if self.runs.is_empty() {
            self.frames.clear();
            self.frames.pad(self.head);
            self.unsent_start = self.head;
            self.next_fragment_start = None;
        } else if self.unsent_start >= MAX_BATCH_BYTES && self.unsent_start * 2 >= self.frames.len()
        {
            let trim_len = self.unsent_start - self.head;

            self.frames.remove_front(trim_len);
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

    fn covers_unsent_frames(&self, slice: &PlannedSlice) -> bool {
        slice.start == self.unsent_start
            && slice.end == self.frames.len()
            && self.next_fragment_start.is_none()
    }

    fn single_bundle(&self) -> Option<Bundle> {
        let bundle = self.runs.front()?.bundle;

        self.runs
            .iter()
            .all(|run| run.bundle == bundle)
            .then_some(bundle)
    }
}

struct PlannedSlice {
    outbox: usize,
    connection: Option<ConnectionId>,
    start: usize,
    end: usize,
    content: SliceContent,
}

#[derive(Clone, Copy)]
enum SliceContent {
    Frames {
        last: usize,
    },
    Fragment {
        ends: bool,
        ends_frame: bool,
        skip: usize,
    },
}

impl PlannedSlice {
    fn create_frames(
        outbox: usize,
        connection: Option<ConnectionId>,
        start: usize,
        end: usize,
        last: usize,
    ) -> Self {
        Self {
            outbox,
            connection,
            start,
            end,
            content: SliceContent::Frames { last },
        }
    }

    fn create_fragment(
        outbox: usize,
        connection: Option<ConnectionId>,
        start: usize,
        content_start: usize,
        end: usize,
        frame_end: usize,
        frame_ends: bool,
    ) -> Self {
        let ends_frame = end == frame_end;

        Self {
            outbox,
            connection,
            start,
            end,
            content: SliceContent::Fragment {
                ends: ends_frame && frame_ends,
                ends_frame,
                skip: content_start - start,
            },
        }
    }
}

struct Planner<'a> {
    frames: &'a [u8],
    outbox: usize,
    share_left: usize,
    fragment_size: usize,
    has_frames: bool,
    slices: &'a mut Vec<PlannedSlice>,
}

impl Planner<'_> {
    fn run(&mut self, run: &Run, start: usize) -> bool {
        if run.end - start <= self.share_left {
            debug_assert_eq!(
                Outbox::find_frame_end(self.frames, run.last, run.end),
                Some(run.end)
            );
            self.share_left -= run.end - start;
            self.push(run, start, run.end, run.last);

            return self.share_left > 0;
        }

        let mut end = start;
        let mut last = None;

        while end < run.end {
            let Some(frame_end) = Outbox::find_frame_end(self.frames, end, run.end) else {
                return false;
            };
            let size = frame_end - end;

            if size <= self.share_left {
                self.share_left -= size;
                last = Some(end);
                end = frame_end;
                continue;
            }

            let first = !self.has_frames && last.is_none();

            if size > self.fragment_size && (first || self.share_left >= MIN_FRAGMENT_BYTES) {
                if let Some(last) = last {
                    self.push(run, start, end, last);
                }

                let fragment_size = if first {
                    self.fragment_size
                } else {
                    self.share_left
                };
                let Some((content_start, frame_ends)) =
                    Outbox::find_fragment_content(self.frames, end)
                else {
                    return false;
                };
                let fragment = PlannedSlice::create_fragment(
                    self.outbox,
                    run.connection,
                    end,
                    content_start,
                    (content_start + fragment_size).min(frame_end),
                    frame_end,
                    frame_ends,
                );

                self.slices.push(fragment);

                return false;
            }

            if first && size <= self.fragment_size {
                self.share_left = 0;
                last = Some(end);
                end = frame_end;
            }

            break;
        }

        if let Some(last) = last {
            self.push(run, start, end, last);
        }

        end == run.end && self.share_left > 0
    }

    fn plan_next_fragment(&mut self, run: &Run, frame_start: usize, fragment_start: usize) {
        let Some(frame_end) = Outbox::find_frame_end(self.frames, frame_start, run.end) else {
            return;
        };
        let Some((_, frame_ends)) = Outbox::find_fragment_content(self.frames, frame_start) else {
            return;
        };
        let fragment = PlannedSlice::create_fragment(
            self.outbox,
            run.connection,
            fragment_start,
            fragment_start,
            (fragment_start + self.fragment_size).min(frame_end),
            frame_end,
            frame_ends,
        );

        self.slices.push(fragment);
    }

    fn push(&mut self, run: &Run, start: usize, end: usize, last: usize) {
        let frames = PlannedSlice::create_frames(self.outbox, run.connection, start, end, last);

        self.slices.push(frames);
        self.has_frames = true;
    }
}

pub(super) enum NextBatch {
    Ready { start: usize },
    Failure,
    Complete,
}

#[derive(Default)]
pub(crate) struct FlushState {
    single_outbox: Option<(usize, Bundle)>,
    multi_bundle_outbox: Option<usize>,
    bundles: Vec<Bundle>,
    order: FxHashMap<Bundle, usize>,
    multi_outboxes: FxHashMap<Bundle, Vec<usize>>,
    ready_order: Vec<usize>,
    next: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct OutboxKey {
    role: Role,
    channel: u32,
}

#[derive(Default)]
pub(super) struct OutboxContainer {
    outboxes: Vec<Outbox>,
    index: FxHashMap<OutboxKey, usize>,
    last: Option<(OutboxKey, usize)>,
    ready: Vec<usize>,
    pending_bytes: usize,
    deferred_bytes: usize,
    slices: Vec<PlannedSlice>,
    header: BinaryWriter,
    pub(super) aliases: LocalAliasRegistry,
    pub(super) capacity: usize,
}

impl OutboxContainer {
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            ..Self::default()
        }
    }

    pub(super) fn write(
        &mut self,
        route: Route,
        bundle: Bundle,
        minor: u16,
        max_frame: usize,
        queued_bytes: usize,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if !self.has_capacity(queued_bytes) {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        let index = self.resolve_outbox(route.from, route.channel);
        let outbox = &mut self.outboxes[index];
        let start = outbox.frames.len();
        let mut frames = FrameEncoder::new(&mut outbox.frames, minor);
        let outcome = write(&mut frames);
        let last = frames.last_frame_start();
        let end = outbox.frames.len();

        if end - start > max_frame {
            outbox.frames.truncate(start);

            return Err(Error::Rejection(ErrorCode::Overload));
        }

        match last.filter(|&last| last >= start && end > start) {
            Some(last) => {
                if !outbox.ready {
                    outbox.ready = true;
                    self.ready.push(index);
                }

                outbox.append(route.connection, bundle, end, last);
                self.pending_bytes += end - start;
            }
            None => outbox.frames.truncate(start),
        }

        outcome
    }

    pub(super) fn has_capacity(&self, queued_bytes: usize) -> bool {
        self.pending_bytes.saturating_add(queued_bytes) < MAX_BUFFERED_BYTES
    }

    pub(super) fn is_full(&self) -> bool {
        self.pending_bytes >= self.deferred_bytes + MAX_BATCH_BYTES
    }

    pub(super) fn is_empty(&self) -> bool {
        self.pending_bytes == 0
    }

    pub(super) fn begin_flush(&self, flush: &mut FlushState) {
        flush.next = 0;
        flush.bundles.clear();
        flush.single_outbox = None;
        flush.multi_bundle_outbox = None;
        if let [index] = self.ready[..]
            && let Some(bundle) = self.outboxes[index].single_bundle()
        {
            flush.single_outbox = Some((index, bundle));

            return;
        }

        flush.order.clear();
        if let [index] = self.ready[..] {
            // One channel already has its bundles in send order. A repeated bundle
            // after a different one must wait for the next flush.
            flush.multi_bundle_outbox = Some(index);
            for run in &self.outboxes[index].runs {
                if flush.bundles.last() == Some(&run.bundle) {
                    continue;
                }
                if flush
                    .order
                    .insert(run.bundle, flush.bundles.len())
                    .is_some()
                {
                    break;
                }
                flush.bundles.push(run.bundle);
            }
            return;
        }
        flush.multi_outboxes.clear();
        flush.ready_order.clear();
        flush.ready_order.resize(self.outboxes.len(), usize::MAX);
        for (ready_position, &index) in self.ready.iter().enumerate() {
            flush.ready_order[index] = ready_position;

            let outbox = &self.outboxes[index];

            for run in &outbox.runs {
                if let Entry::Vacant(entry) = flush.order.entry(run.bundle) {
                    entry.insert(flush.bundles.len());
                    flush.bundles.push(run.bundle);
                }
            }

            if let Some(head_run) = outbox.runs.front() {
                flush
                    .multi_outboxes
                    .entry(head_run.bundle)
                    .or_default()
                    .push(index);
            }
        }
    }

    pub(super) fn take_next(
        &mut self,
        flush: &mut FlushState,
        writer: &mut BinaryWriter,
    ) -> NextBatch {
        if let Some((index, bundle)) = flush.single_outbox.take() {
            return self.take(bundle, &[index], writer);
        }

        if let Some(index) = flush.multi_bundle_outbox {
            let Some(&bundle) = flush.bundles.get(flush.next) else {
                return NextBatch::Complete;
            };
            if self.outboxes[index]
                .runs
                .front()
                .is_none_or(|run| run.bundle != bundle)
            {
                return NextBatch::Complete;
            }
            flush.next += 1;
            return self.take(bundle, &[index], writer);
        }

        loop {
            let at = flush.next;
            let Some(&bundle) = flush.bundles.get(at) else {
                return NextBatch::Complete;
            };

            flush.next += 1;

            let Some(mut outboxes) = flush.multi_outboxes.remove(&bundle) else {
                continue;
            };

            outboxes.sort_unstable_by_key(|&index| {
                flush.ready_order.get(index).copied().unwrap_or(usize::MAX)
            });

            let batch_start = self.take(bundle, &outboxes, writer);

            for index in outboxes {
                let Some(head_run) = self.outboxes[index].runs.front() else {
                    continue;
                };

                if flush
                    .order
                    .get(&head_run.bundle)
                    .is_some_and(|&order| order > at)
                {
                    flush
                        .multi_outboxes
                        .entry(head_run.bundle)
                        .or_default()
                        .push(index);
                }
            }

            return batch_start;
        }
    }

    pub(super) fn end_flush(&mut self) {
        // Full batches pending from a fragmented write already have a
        // scheduled flush. Count new writes toward the next synchronous flush.
        self.deferred_bytes = if self.pending_bytes >= MAX_BATCH_BYTES {
            self.pending_bytes
        } else {
            0
        };
        let outboxes = &mut self.outboxes;

        self.ready.retain(|&index| {
            let outbox = &mut outboxes[index];

            outbox.ready = !outbox.runs.is_empty();

            outbox.ready
        });
    }

    fn take(&mut self, bundle: Bundle, outboxes: &[usize], writer: &mut BinaryWriter) -> NextBatch {
        let share = MAX_BATCH_BYTES / outboxes.len();
        let mut slices = std::mem::take(&mut self.slices);

        slices.clear();
        for &index in outboxes {
            self.outboxes[index].plan(bundle, share, &mut slices, index);
        }

        let batch_offset = self.write_batch(&slices, writer);

        for slice in &slices {
            self.pending_bytes -= slice.end - slice.start;

            let outbox = &mut self.outboxes[slice.outbox];

            match slice.content {
                SliceContent::Frames { .. } => outbox.take(slice.end),
                SliceContent::Fragment { ends_frame, .. } => {
                    outbox.commit_fragment(slice.end, ends_frame);
                }
            }
        }

        for &index in outboxes {
            self.outboxes[index].compact();
        }

        self.slices = slices;
        self.aliases.reclaim_aliases();

        match batch_offset {
            Ok(start) => NextBatch::Ready { start },
            Err(_) => NextBatch::Failure,
        }
    }

    pub(super) fn clear(&mut self) {
        self.outboxes.clear();
        self.index.clear();
        self.last = None;
        self.ready.clear();
        self.pending_bytes = 0;
        self.deferred_bytes = 0;
        self.aliases.clear();
    }

    fn resolve_outbox(&mut self, from: Role, channel: u32) -> usize {
        let key = OutboxKey {
            role: from,
            channel,
        };

        if let Some((last, index)) = self.last
            && last == key
        {
            return index;
        }

        let reserved_header = self.capacity;
        let outboxes = &mut self.outboxes;
        let index = *self.index.entry(key).or_insert_with(|| {
            outboxes.push(Outbox::new(from, channel, reserved_header));

            outboxes.len() - 1
        });

        self.last = Some((key, index));

        index
    }

    fn write_batch(
        &mut self,
        slices: &[PlannedSlice],
        writer: &mut BinaryWriter,
    ) -> Result<usize, Error> {
        if let [slice] = slices
            && let SliceContent::Frames { last } = slice.content
            && self.outboxes[slice.outbox].covers_unsent_frames(slice)
        {
            return self.write_in_place(slice, last, writer);
        }

        let count = u32::try_from(slices.len()).expect("fewer than 2^32 slices");
        if writer.bytes_mut().capacity() == 0 {
            let payload: usize = slices.iter().map(|slice| slice.end - slice.start).sum();
            writer
                .bytes_mut()
                .reserve(self.capacity + payload + RESERVED_HEADER_BYTES * slices.len());
        }
        let mut writer =
            BatchWriter::with_reserved_header(writer, self.capacity, CORE_MAJOR, count)?;

        for slice in slices {
            let outbox = &self.outboxes[slice.outbox];
            let key = self
                .aliases
                .assign_key(outbox.create_route(slice.connection));
            let frames = &outbox.frames.as_slice()[slice.start..slice.end];

            match slice.content {
                SliceContent::Frames { last } => {
                    writer.write_slice(key, frames, last - slice.start)?;
                }
                SliceContent::Fragment { ends, skip, .. } => {
                    writer.write_fragment(key, &frames[skip..], ends)?;
                }
            }
        }

        Ok(self.capacity)
    }

    fn write_in_place(
        &mut self,
        slice: &PlannedSlice,
        last: usize,
        writer: &mut BinaryWriter,
    ) -> Result<usize, Error> {
        let outbox = &mut self.outboxes[slice.outbox];
        let key = self
            .aliases
            .assign_key(outbox.create_route(slice.connection));

        self.header.clear();
        BatchWriter::with_reserved_header(&mut self.header, 0, CORE_MAJOR, 1)?.write_key(key)?;

        let start = slice.start - self.header.len();

        debug_assert!(
            start >= self.capacity,
            "the reserved header room fits a batch's header and key"
        );

        let frames = outbox.frames.bytes_mut();
        let length_bytes = BatchWriter::measure_length_header(&frames[last + 1..])?;

        frames[last] |= LAST_FRAME;
        frames.copy_within(last + 1 + length_bytes..slice.end, last + 1);
        frames.truncate(slice.end - length_bytes);
        frames[start..slice.start].copy_from_slice(self.header.as_slice());

        let spare = std::mem::take(writer.bytes_mut());

        *writer.bytes_mut() = std::mem::replace(frames, spare);

        Ok(start)
    }
}

#[cfg(test)]
#[path = "tests/outbox.rs"]
mod tests;
