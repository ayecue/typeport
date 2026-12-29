use std::collections::VecDeque;

use duplex_core::ConnectionId;
use typecast_binary::BinaryReader;

use super::Outbox;
use crate::definition::FrameKind;
use crate::frame::LAST_FRAME;
use crate::output::ordered::slice::Run;

impl Outbox {
    pub(in crate::output::ordered) fn commit_fragment(&mut self, to: usize, ends: bool) {
        if ends {
            self.next_fragment_start = None;
            self.take(to);
        } else {
            self.next_fragment_start = Some(to);
        }
    }

    pub(in crate::output::ordered) fn take(&mut self, to: usize) {
        let length = to - self.unsent_start;
        let delivery = self.delivery_bytes.min(length);

        self.delivery_bytes -= delivery;
        self.ordered_offset = self.ordered_offset.wrapping_add((length - delivery) as u64);
        self.unsent_start = to;
        while self.runs.front().is_some_and(|run| run.end <= to) {
            self.runs.pop_front();
        }
    }

    pub(in crate::output::ordered) fn runs(&self) -> &VecDeque<Run<ConnectionId>> {
        &self.runs
    }

    pub(in crate::output::ordered) fn unsent_start(&self) -> usize {
        self.unsent_start
    }

    pub(in crate::output::ordered) fn next_fragment_start(&self) -> Option<usize> {
        self.next_fragment_start
    }

    pub(in crate::output::ordered) fn frame_end(&self, at: usize, end: usize) -> Option<usize> {
        let frames = self.frames().as_slice();
        let mut reader = BinaryReader::new(&frames[at + 1..end]);
        let length = reader.read_length().ok()?;

        Some(at + 1 + reader.position() + length)
    }

    pub(in crate::output::ordered) fn fragment_content(&self, at: usize) -> Option<(usize, bool)> {
        let frames = self.frames().as_slice();

        if frames[at] & !LAST_FRAME != FrameKind::Fragment.byte() {
            return Some((at, true));
        }

        let mut reader = BinaryReader::new(&frames[at + 1..]);

        reader.read_length().ok()?;

        let ends_at = at + 1 + reader.position();

        Some((ends_at + 1, *frames.get(ends_at)? != 0))
    }
}

#[cfg(test)]
#[path = "tests/fragment.rs"]
mod tests;
