use duplex_strategy::Bundle;

pub(in crate::output::ordered) struct Run<C> {
    pub(in crate::output::ordered) connection: Option<C>,
    pub(in crate::output::ordered) bundle: Bundle,
    pub(in crate::output::ordered) end: usize,
    pub(in crate::output::ordered) last: usize,
}

pub(in crate::output::ordered) struct PlannedSlice<C> {
    pub(in crate::output::ordered) outbox: usize,
    pub(in crate::output::ordered) connection: Option<C>,
    pub(in crate::output::ordered) start: usize,
    pub(in crate::output::ordered) end: usize,
    pub(in crate::output::ordered) content: SliceContent,
}

#[derive(Clone, Copy)]
pub(in crate::output::ordered) enum SliceContent {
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
    pub(in crate::output::ordered) fn create_frames(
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

    pub(in crate::output::ordered) fn create_fragment(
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
