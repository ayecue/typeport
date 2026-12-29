use duplex_strategy::{Bundle, OrderedQueues, OrderedStrategy, OutboxGrant};
use duplex_strategy_batch::BatchStrategy;

use super::outbox::{MetadataOutbox, QueueSet};

pub struct Flush {
    pub outboxes: Vec<MetadataOutbox>,
    pub strategy: BatchStrategy,
    pub grants: Vec<OutboxGrant>,
}

impl Flush {
    pub fn new(outboxes: Vec<MetadataOutbox>) -> Self {
        Self {
            outboxes,
            strategy: BatchStrategy::new(),
            grants: Vec::new(),
        }
    }

    pub fn begin(&mut self) {
        let ready: Vec<usize> = self
            .outboxes
            .iter()
            .enumerate()
            .filter_map(|(index, outbox)| (!outbox.is_empty()).then_some(index))
            .collect();

        self.begin_with(&ready);
    }

    pub fn begin_with(&mut self, ready: &[usize]) {
        self.strategy.begin(ready, &QueueSet(&self.outboxes));
    }

    pub fn commit_next(&mut self) -> Option<Vec<(usize, Bundle, usize)>> {
        if !self
            .strategy
            .plan(&QueueSet(&self.outboxes), &mut self.grants)
        {
            return None;
        }

        let committed: Vec<_> = self
            .grants
            .iter()
            .map(|grant| {
                let bytes = self.outboxes[grant.outbox].consume_bundle(grant.bundle);

                (grant.outbox, grant.bundle, bytes)
            })
            .collect();

        self.strategy.commit(&QueueSet(&self.outboxes));

        Some(committed)
    }

    pub fn commit_route(&mut self, index: usize) -> Option<(usize, Bundle, usize)> {
        self.strategy.exclude(index);

        let bundle = self
            .outboxes
            .get(index)
            .and_then(|_| QueueSet(&self.outboxes).front_bundle(index))?;
        let bytes = self.outboxes[index].consume_bundle(bundle);

        Some((index, bundle, bytes))
    }
}
