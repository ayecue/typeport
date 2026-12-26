use std::collections::VecDeque;

use duplex_core::ConnectionId;
use duplex_strategy::{Bundle, PlannedSlice, Run};
use typecast_binary::BinaryWriter;

use crate::definition::Role;
use crate::frame::Route;

pub(in crate::output::batch) const RESERVED_HEADER_BYTES: usize = 16;

pub(in crate::output::batch) struct Outbox {
    from: Role,
    channel: u32,
    head: usize,
    // The encoder takes ownership during codec calls. Only nested writes need a second buffer.
    frames: Option<Box<BinaryWriter>>,
    pub(super) unsent_start: usize,
    pub(super) byte_offset: u64,
    pub(super) next_fragment_start: Option<usize>,
    pub(super) runs: VecDeque<Run<ConnectionId>>,
    ready: bool,
}

impl Outbox {
    pub(in crate::output::batch) fn new(from: Role, channel: u32, reserved_header: usize) -> Self {
        let head = reserved_header + RESERVED_HEADER_BYTES;
        let mut frames = Box::new(BinaryWriter::new());

        frames.pad(head);

        Self {
            from,
            channel,
            head,
            frames: Some(frames),
            unsent_start: head,
            byte_offset: 0,
            next_fragment_start: None,
            runs: VecDeque::new(),
            ready: false,
        }
    }

    pub(in crate::output::batch) fn create_route(&self, connection: Option<ConnectionId>) -> Route {
        Route {
            from: self.from,
            channel: self.channel,
            connection,
        }
    }

    pub(in crate::output::batch) fn frames(&self) -> &BinaryWriter {
        self.frames.as_deref().expect("encoding ends before flush")
    }

    pub(in crate::output::batch) fn frames_mut(&mut self) -> &mut BinaryWriter {
        self.frames.get_or_insert_default()
    }

    pub(in crate::output::batch) fn is_ready(&self) -> bool {
        self.ready
    }

    pub(in crate::output::batch) fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
    }

    pub(in crate::output::batch) fn has_runs(&self) -> bool {
        !self.runs.is_empty()
    }

    pub(in crate::output::batch) fn progress(&self) -> (u64, usize, bool) {
        (
            self.byte_offset,
            self.runs
                .back()
                .map_or(0, |run| run.end - self.unsent_start),
            self.next_fragment_start.is_some(),
        )
    }

    #[inline]
    pub(in crate::output::batch) fn append(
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

    pub(in crate::output::batch) fn append_frame(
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

    #[expect(
        clippy::unnecessary_box_returns,
        reason = "reuse the same allocation across frames, moving only the pointer"
    )]
    pub(in crate::output::batch) fn take_writer(&mut self) -> Box<BinaryWriter> {
        self.frames.take().unwrap_or_else(Self::new_inner_writer)
    }

    #[cold]
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "matches the reusable frame buffer"
    )]
    fn new_inner_writer() -> Box<BinaryWriter> {
        Box::default()
    }

    pub(in crate::output::batch) fn restore_frame(
        &mut self,
        writer: Box<BinaryWriter>,
        start: usize,
    ) {
        if let Some(inner_writer) = self.frames.replace(writer) {
            self.insert_inner_frames(start, inner_writer.as_slice());
        }
    }

    #[cold]
    fn insert_inner_frames(&mut self, start: usize, bytes: &[u8]) {
        let writer = self.frames_mut();

        writer.write_raw(bytes);
        writer.bytes_mut()[start..].rotate_right(bytes.len());
    }

    pub(in crate::output::batch) fn prepend(&mut self, route: Route, bundle: Bundle, bytes: &[u8]) {
        debug_assert!(self.next_fragment_start.is_none());

        let start = self.unsent_start;
        let frames = self.frames_mut();

        frames.write_raw(bytes);
        frames.bytes_mut()[start..].rotate_right(bytes.len());
        for run in &mut self.runs {
            run.end += bytes.len();
            run.last += bytes.len();
        }

        self.runs.push_front(Run {
            connection: route.connection,
            bundle,
            end: self.unsent_start + bytes.len(),
            last: self.unsent_start,
        });
    }

    pub(in crate::output::batch) fn compact(&mut self) {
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

    pub(in crate::output::batch) fn covers_unsent_frames(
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
