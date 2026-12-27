use duplex_strategy::{OrderedFrames, OrderedPlanner, PlannedSlice};

use crate::pass::{BundlePass, Group};
use crate::plan::{MAX_BATCH_BYTES, RangePlanner};

#[derive(Default)]
pub struct BatchPlanner {
    pass: BundlePass,
    active: Option<Vec<usize>>,
}

impl OrderedPlanner for BatchPlanner {
    const TARGET_BYTES: usize = MAX_BATCH_BYTES;

    fn flush_threshold(pending_bytes: usize) -> usize {
        if pending_bytes >= MAX_BATCH_BYTES {
            pending_bytes + MAX_BATCH_BYTES
        } else {
            MAX_BATCH_BYTES
        }
    }

    fn begin(&mut self, ready: &[usize], frames: &[impl OrderedFrames]) {
        self.pass.start(ready, frames);
    }

    fn plan<F: OrderedFrames>(
        &mut self,
        frames: &[F],
        slices: &mut Vec<PlannedSlice<F::Connection>>,
    ) -> bool {
        match self.pass.next_group(frames) {
            None => return false,
            Some(Group::Single(bundle, index)) => {
                RangePlanner::plan_batch(frames, bundle, &[index], slices);
            }
            Some(Group::Multi(bundle, indices)) => {
                RangePlanner::plan_batch(frames, bundle, &indices, slices);
                self.active = Some(indices);
            }
        }
        true
    }

    fn plan_route<F: OrderedFrames>(
        &mut self,
        index: usize,
        frames: &[F],
        slices: &mut Vec<PlannedSlice<F::Connection>>,
    ) {
        self.pass.exclude(index);
        let bundle = frames[index].runs().front().unwrap().bundle;
        RangePlanner::plan_batch(frames, bundle, &[index], slices);
    }

    fn commit(&mut self, frames: &[impl OrderedFrames]) {
        if let Some(group) = self.active.take() {
            self.pass.advance(frames, group);
        }
    }
}
