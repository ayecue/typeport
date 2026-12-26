use duplex_strategy::{OrderedFrames, OrderedPlanner, PlannedSlice};
use duplex_strategy_batch::BatchPlanner;

use super::outbox::MetadataOutbox;

/// Plans and commits batches of the outboxes like a transport's writer.
pub struct Flush {
    pub planner: BatchPlanner,
    pub outboxes: Vec<MetadataOutbox>,
    pub slices: Vec<PlannedSlice<u32>>,
}

impl Flush {
    pub fn new(outboxes: Vec<MetadataOutbox>) -> Self {
        Self {
            planner: BatchPlanner::default(),
            outboxes,
            slices: Vec::new(),
        }
    }

    pub fn begin(&mut self) {
        let ready: Vec<_> = (0..self.outboxes.len())
            .filter(|&index| !self.outboxes[index].runs().is_empty())
            .collect();

        self.begin_with(&ready);
    }

    pub fn begin_with(&mut self, ready: &[usize]) {
        self.planner.begin(ready, &self.outboxes);
    }

    /// Returns the outbox, start and end of each slice in the next batch.
    pub fn commit_next(&mut self) -> Option<Vec<(usize, usize, usize)>> {
        if !self.planner.plan(&self.outboxes, &mut self.slices) {
            return None;
        }

        self.commit_slices();
        self.planner.commit(&self.outboxes);

        Some(self.describe_slices())
    }

    pub fn commit_route(&mut self, index: usize) -> Vec<(usize, usize, usize)> {
        self.planner
            .plan_route(index, &self.outboxes, &mut self.slices);
        self.commit_slices();

        self.describe_slices()
    }

    fn commit_slices(&mut self) {
        for slice in &self.slices {
            self.outboxes[slice.outbox].commit(slice);
        }
    }

    fn describe_slices(&self) -> Vec<(usize, usize, usize)> {
        self.slices
            .iter()
            .map(|slice| (slice.outbox, slice.start, slice.end))
            .collect()
    }
}
