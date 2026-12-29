use duplex_core::ConnectionId;
use duplex_strategy::{Bundle, OutboxGrant};

use super::outbox::Outbox;
use super::slice::{PlannedSlice, Run};

/// Executes validated strategy grants against transport-owned `Outbox` buffers.
///
/// The slicer enforces every protocol safety invariant independently of the strategy:
/// monotonic byte progression from `unsent_start`, deduplicated routes per batch,
/// matching front bundle, and fragment continuity.
pub(in crate::output::ordered) struct RangeSlicer<'a, 's> {
    outbox: &'a Outbox,
    index: usize,
    share_left: usize,
    fragment_size: usize,
    min_fragment: usize,
    frames_left: Option<usize>,
    has_frames: bool,
    slices: &'s mut Vec<PlannedSlice<ConnectionId>>,
}

impl RangeSlicer<'_, '_> {
    pub(in crate::output::ordered) fn plan_grants(
        outboxes: &[Outbox],
        grants: &[OutboxGrant],
        slices: &mut Vec<PlannedSlice<ConnectionId>>,
    ) {
        slices.clear();

        for (grant_pos, grant) in grants.iter().enumerate() {
            let Some(outbox) = outboxes.get(grant.outbox) else {
                continue;
            };

            if grants[..grant_pos]
                .iter()
                .any(|prev| prev.outbox == grant.outbox)
            {
                continue;
            }

            if outbox.front_bundle() != Some(grant.bundle) {
                continue;
            }

            Self::plan_grant(outbox, *grant, slices);
        }
    }

    pub(in crate::output::ordered) fn plan_delivery_route(
        outboxes: &[Outbox],
        index: usize,
        target_bytes: usize,
        slices: &mut Vec<PlannedSlice<ConnectionId>>,
    ) {
        slices.clear();

        let Some(outbox) = outboxes.get(index) else {
            return;
        };
        let Some(bundle) = outbox.front_bundle() else {
            return;
        };
        let budget = target_bytes.max(1);
        let grant = OutboxGrant::budget(index, bundle, budget, budget, budget);

        Self::plan_grant(outbox, grant, slices);
    }

    pub(in crate::output::ordered) fn plan_grant(
        outbox: &Outbox,
        grant: OutboxGrant,
        slices: &mut Vec<PlannedSlice<ConnectionId>>,
    ) {
        let share = grant.byte_budget.max(1);
        let fragment_size = grant.fragment_size.max(1);
        let min_fragment = grant.min_fragment.max(1);
        let frames_left = grant.max_frames.map(|limit| limit.max(1));

        RangeSlicer {
            outbox,
            index: grant.outbox,
            share_left: share,
            fragment_size,
            min_fragment,
            frames_left,
            has_frames: false,
            slices,
        }
        .plan_outbox(grant.bundle);
    }

    fn plan_outbox(&mut self, bundle: Bundle) {
        let mut runs = self
            .outbox
            .runs()
            .iter()
            .take_while(|run| run.bundle == bundle);

        if let Some(fragment_start) = self.outbox.next_fragment_start() {
            if let Some(run) = runs.next() {
                self.plan_next_fragment(run, self.outbox.unsent_start(), fragment_start);
            }

            return;
        }

        let mut start = self.outbox.unsent_start();

        for run in runs {
            if !self.plan_run(run, start) {
                return;
            }

            start = run.end;
        }
    }

    fn plan_run(&mut self, run: &Run<ConnectionId>, start: usize) -> bool {
        if self.frames_left.is_none() && run.end - start <= self.share_left {
            debug_assert_eq!(self.outbox.frame_end(run.last, run.end), Some(run.end));
            self.share_left -= run.end - start;
            self.push(run, start, run.end, run.last);

            return self.share_left > 0;
        }

        let mut end = start;
        let mut last = None;

        while end < run.end {
            if self.frames_left == Some(0) {
                break;
            }

            let Some(frame_end) = self.outbox.frame_end(end, run.end) else {
                return false;
            };
            let size = frame_end - end;

            if size <= self.share_left {
                self.share_left -= size;
                if let Some(remaining) = &mut self.frames_left {
                    *remaining -= 1;
                }

                last = Some(end);
                end = frame_end;
                continue;
            }

            let first = !self.has_frames && last.is_none();

            if size > self.fragment_size && (first || self.share_left >= self.min_fragment) {
                if let Some(last) = last {
                    self.push(run, start, end, last);
                }

                let fragment_size = if first {
                    self.fragment_size
                } else {
                    self.share_left
                };

                self.push_first_fragment(run, end, frame_end, fragment_size);

                return false;
            }

            if first && size <= self.fragment_size {
                self.share_left = 0;
                if let Some(remaining) = &mut self.frames_left {
                    *remaining -= 1;
                }

                last = Some(end);
                end = frame_end;
            }

            break;
        }

        if let Some(last) = last {
            self.push(run, start, end, last);
        }

        end == run.end && self.share_left > 0 && self.frames_left != Some(0)
    }

    fn push_first_fragment(
        &mut self,
        run: &Run<ConnectionId>,
        frame_start: usize,
        frame_end: usize,
        size: usize,
    ) {
        let Some((content_start, frame_ends)) = self.outbox.fragment_content(frame_start) else {
            return;
        };
        let end = (content_start + size).min(frame_end);

        self.slices.push(PlannedSlice::create_fragment(
            self.index,
            run.connection,
            frame_start,
            content_start,
            end,
            frame_end,
            frame_ends,
        ));
    }

    fn plan_next_fragment(
        &mut self,
        run: &Run<ConnectionId>,
        frame_start: usize,
        fragment_start: usize,
    ) {
        let Some(frame_end) = self.outbox.frame_end(frame_start, run.end) else {
            return;
        };
        let Some((_, frame_ends)) = self.outbox.fragment_content(frame_start) else {
            return;
        };
        let end = (fragment_start + self.fragment_size).min(frame_end);

        self.slices.push(PlannedSlice::create_fragment(
            self.index,
            run.connection,
            fragment_start,
            fragment_start,
            end,
            frame_end,
            frame_ends,
        ));
    }

    fn push(&mut self, run: &Run<ConnectionId>, start: usize, end: usize, last: usize) {
        let frames = PlannedSlice::create_frames(self.index, run.connection, start, end, last);

        self.slices.push(frames);
        self.has_frames = true;
    }
}
