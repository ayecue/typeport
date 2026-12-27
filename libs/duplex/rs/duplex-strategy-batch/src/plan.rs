use duplex_strategy::{Bundle, OrderedFrames, PlannedSlice, Run};

use crate::fragment::{Fragment, MIN_FRAGMENT_BYTES};

pub const MAX_BATCH_BYTES: usize = 64 * 1024;

/// Selects the frames, or the fragment of a frame, that one outbox adds to a batch.
pub(crate) struct RangePlanner<'a, F: OrderedFrames> {
    frames: &'a F,
    outbox: usize,
    share_left: usize,
    fragment_size: usize,
    has_frames: bool,
    slices: &'a mut Vec<PlannedSlice<F::Connection>>,
}

impl<'a, F: OrderedFrames> RangePlanner<'a, F> {
    pub(crate) fn plan_batch(
        frames: &'a [F],
        bundle: Bundle,
        outboxes: &[usize],
        slices: &'a mut Vec<PlannedSlice<F::Connection>>,
    ) {
        let share = MAX_BATCH_BYTES / outboxes.len();

        slices.clear();
        for &outbox in outboxes {
            RangePlanner {
                frames: &frames[outbox],
                outbox,
                share_left: share,
                fragment_size: share.max(MIN_FRAGMENT_BYTES),
                has_frames: false,
                slices,
            }
            .plan_outbox(bundle);
        }
    }

    fn plan_outbox(&mut self, bundle: Bundle) {
        let mut runs = self
            .frames
            .runs()
            .iter()
            .take_while(|run| run.bundle == bundle);

        if let Some(fragment_start) = self.frames.next_fragment_start() {
            if let Some(run) = runs.next() {
                self.plan_next_fragment(run, self.frames.unsent_start(), fragment_start);
            }

            return;
        }

        let mut start = self.frames.unsent_start();

        for run in runs {
            if !self.plan_run(run, start) {
                return;
            }

            start = run.end;
        }
    }

    fn plan_run(&mut self, run: &Run<F::Connection>, start: usize) -> bool {
        if run.end - start <= self.share_left {
            debug_assert_eq!(self.frames.frame_end(run.last, run.end), Some(run.end));
            self.share_left -= run.end - start;
            self.push(run, start, run.end, run.last);

            return self.share_left > 0;
        }

        let mut end = start;
        let mut last = None;

        while end < run.end {
            let Some(frame_end) = self.frames.frame_end(end, run.end) else {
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
                let Some(fragment) =
                    Fragment::create_first(self.frames, end, frame_end, fragment_size)
                else {
                    return false;
                };

                self.slices
                    .push(fragment.into_slice(self.outbox, run.connection));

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

    fn plan_next_fragment(
        &mut self,
        run: &Run<F::Connection>,
        frame_start: usize,
        fragment_start: usize,
    ) {
        let Some(frame_end) = self.frames.frame_end(frame_start, run.end) else {
            return;
        };
        let Some(fragment) = Fragment::create_next(
            self.frames,
            frame_start,
            frame_end,
            fragment_start,
            self.fragment_size,
        ) else {
            return;
        };

        self.slices
            .push(fragment.into_slice(self.outbox, run.connection));
    }

    fn push(&mut self, run: &Run<F::Connection>, start: usize, end: usize, last: usize) {
        let frames = PlannedSlice::create_frames(self.outbox, run.connection, start, end, last);

        self.slices.push(frames);
        self.has_frames = true;
    }
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
