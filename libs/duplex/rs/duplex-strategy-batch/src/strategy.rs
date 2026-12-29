use duplex_strategy::{OrderedQueues, OrderedStrategy, OutboxGrant};

use crate::pass::{BundlePass, Group};

pub const MAX_BATCH_BYTES: usize = 64 * 1024;
pub const MIN_FRAGMENT_BYTES: usize = 16 * 1024;

/// Default ordered strategy: groups frames by bundle, shares a 64 KiB batch budget across
/// ready channels, and fragments frames larger than a channel's share (at least 16 KiB).
pub struct BatchStrategy {
    target_bytes: usize,
    min_fragment_bytes: usize,
    pass: BundlePass,
    active: Option<Vec<usize>>,
}

impl BatchStrategy {
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES)
    }

    #[must_use]
    pub fn with_limits(target_bytes: usize, min_fragment_bytes: usize) -> Self {
        let target_bytes = target_bytes.max(1);
        let min_fragment_bytes = min_fragment_bytes.clamp(1, target_bytes);

        Self {
            target_bytes,
            min_fragment_bytes,
            pass: BundlePass::default(),
            active: None,
        }
    }
}

impl Default for BatchStrategy {
    fn default() -> Self {
        Self::new()
    }
}

impl OrderedStrategy for BatchStrategy {
    fn target_bytes(&self) -> usize {
        self.target_bytes
    }

    fn flush_threshold(&self, pending_bytes: usize) -> usize {
        if pending_bytes >= self.target_bytes {
            pending_bytes.saturating_add(self.target_bytes)
        } else {
            self.target_bytes
        }
    }

    fn begin(&mut self, ready: &[usize], queues: &dyn OrderedQueues) {
        self.pass.start(ready, queues);
    }

    fn plan(&mut self, queues: &dyn OrderedQueues, grants: &mut Vec<OutboxGrant>) -> bool {
        grants.clear();

        match self.pass.next_group(queues) {
            None => false,
            Some(Group::Single(bundle, index)) => {
                grants.push(OutboxGrant::budget(
                    index,
                    bundle,
                    self.target_bytes,
                    self.target_bytes,
                    self.min_fragment_bytes,
                ));

                true
            }
            Some(Group::Multi(bundle, indices)) => {
                let share = (self.target_bytes / indices.len()).max(1);
                let fragment_size = share.max(self.min_fragment_bytes);

                for &index in &indices {
                    grants.push(OutboxGrant::budget(
                        index,
                        bundle,
                        share,
                        fragment_size,
                        self.min_fragment_bytes,
                    ));
                }

                self.active = Some(indices);

                true
            }
        }
    }

    fn exclude(&mut self, outbox: usize) {
        self.pass.exclude(outbox);
    }

    fn commit(&mut self, queues: &dyn OrderedQueues) {
        if let Some(group) = self.active.take() {
            self.pass.advance(queues, group);
        }
    }

    fn reset(&mut self) {
        self.pass.reset();
        self.active = None;
    }
}

#[cfg(test)]
#[path = "tests/strategy.rs"]
mod tests;
