use duplex_strategy::{OrderedFrames, PlannedSlice};

pub const MIN_FRAGMENT_BYTES: usize = 16 * 1024;

pub(crate) struct Fragment {
    start: usize,
    content_start: usize,
    end: usize,
    frame_end: usize,
    frame_ends: bool,
}

impl Fragment {
    /// The first fragment starts at the frame's header, which doesn't count towards `size`.
    pub(crate) fn create_first(
        frames: &impl OrderedFrames,
        frame_start: usize,
        frame_end: usize,
        size: usize,
    ) -> Option<Self> {
        let (content_start, frame_ends) = frames.fragment_content(frame_start)?;

        Some(Self {
            start: frame_start,
            content_start,
            end: (content_start + size).min(frame_end),
            frame_end,
            frame_ends,
        })
    }

    pub(crate) fn create_next(
        frames: &impl OrderedFrames,
        frame_start: usize,
        frame_end: usize,
        start: usize,
        size: usize,
    ) -> Option<Self> {
        let (_, frame_ends) = frames.fragment_content(frame_start)?;

        Some(Self {
            start,
            content_start: start,
            end: (start + size).min(frame_end),
            frame_end,
            frame_ends,
        })
    }

    pub(crate) fn into_slice<C>(self, outbox: usize, connection: Option<C>) -> PlannedSlice<C> {
        PlannedSlice::create_fragment(
            outbox,
            connection,
            self.start,
            self.content_start,
            self.end,
            self.frame_end,
            self.frame_ends,
        )
    }
}
