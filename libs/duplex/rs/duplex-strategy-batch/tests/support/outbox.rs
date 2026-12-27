use std::collections::VecDeque;

use duplex_strategy::{Bundle, OrderedFrames, PlannedSlice, Run, SliceContent};

pub const FIRST: Bundle = Bundle::Key(1);
pub const SECOND: Bundle = Bundle::Key(2);

struct FrameRange {
    start: usize,
    end: usize,
}

/// The ranges of frames whose bytes don't exist, each with a header of `HEADER_BYTES`.
#[derive(Default)]
pub struct MetadataOutbox {
    runs: VecDeque<Run<u32>>,
    frames: Vec<FrameRange>,
    unsent_start: usize,
    next_fragment_start: Option<usize>,
}

impl MetadataOutbox {
    pub const CONNECTION: u32 = 7;
    pub const HEADER_BYTES: usize = 4;

    pub fn with_frames(frames: &[(Bundle, usize)]) -> Self {
        let mut outbox = Self::default();

        for &(bundle, size) in frames {
            outbox.add_frame(bundle, size);
        }

        outbox
    }

    pub fn add_frame(&mut self, bundle: Bundle, size: usize) {
        let start = self.frames.last().map_or(0, |frame| frame.end);
        let end = start + size;

        self.frames.push(FrameRange { start, end });

        match self.runs.back_mut() {
            Some(run) if run.bundle == bundle => {
                run.end = end;
                run.last = start;
            }
            _ => self.runs.push_back(Run {
                connection: Some(Self::CONNECTION),
                bundle,
                end,
                last: start,
            }),
        }
    }

    pub fn commit(&mut self, slice: &PlannedSlice<u32>) {
        if let SliceContent::Fragment {
            ends_frame: false, ..
        } = slice.content
        {
            self.next_fragment_start = Some(slice.end);

            return;
        }

        self.next_fragment_start = None;
        self.unsent_start = slice.end;
        while self.runs.front().is_some_and(|run| run.end <= slice.end) {
            self.runs.pop_front();
        }
    }
}

impl OrderedFrames for MetadataOutbox {
    type Connection = u32;

    fn runs(&self) -> &VecDeque<Run<u32>> {
        &self.runs
    }

    fn unsent_start(&self) -> usize {
        self.unsent_start
    }

    fn next_fragment_start(&self) -> Option<usize> {
        self.next_fragment_start
    }

    fn frame_end(&self, at: usize, end: usize) -> Option<usize> {
        self.frames
            .iter()
            .find(|frame| frame.start == at)
            .map(|frame| frame.end)
            .filter(|&frame_end| frame_end <= end)
    }

    fn fragment_content(&self, at: usize) -> Option<(usize, bool)> {
        Some((at + Self::HEADER_BYTES, true))
    }
}
