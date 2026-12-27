pub struct PlannedSlice<C> {
    pub outbox: usize,
    pub connection: Option<C>,
    pub start: usize,
    pub end: usize,
    pub content: SliceContent,
}

#[derive(Clone, Copy)]
pub enum SliceContent {
    Frames {
        last: usize,
    },
    Fragment {
        ends: bool,
        ends_frame: bool,
        skip: usize,
    },
}

impl<C> PlannedSlice<C> {
    pub fn create_frames(
        outbox: usize,
        connection: Option<C>,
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

    pub fn create_fragment(
        outbox: usize,
        connection: Option<C>,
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

#[cfg(test)]
#[path = "tests/slice.rs"]
mod tests;
