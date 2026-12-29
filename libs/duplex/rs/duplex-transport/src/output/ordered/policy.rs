use std::fmt::Debug;

use duplex_strategy::{OrderedQueues, OrderedStrategy, OutboxGrant};
use duplex_strategy_batch::BatchStrategy;

/// Factory creating per-transport ordered scheduling strategy state.
pub trait OrderedStrategyFactory: Debug + Send + Sync + 'static {
    fn create(&self) -> Box<dyn OrderedStrategy>;
}

/// Zero-overhead static dispatch for the default `BatchStrategy`, with pluggable dynamic
/// dispatch for custom strategies without propagating strategy generics to channels or drivers.
pub(in crate::output) enum OrderedPolicy {
    Batch(BatchStrategy),
    Custom(Box<dyn OrderedStrategy>),
}

impl Default for OrderedPolicy {
    fn default() -> Self {
        Self::Batch(BatchStrategy::new())
    }
}

impl OrderedPolicy {
    pub(in crate::output) fn from_factory(factory: Option<&dyn OrderedStrategyFactory>) -> Self {
        match factory {
            Some(factory) => Self::Custom(factory.create()),
            None => Self::default(),
        }
    }

    #[inline]
    pub(in crate::output) fn is_default_batch(&self) -> bool {
        matches!(self, Self::Batch(_))
    }

    #[inline]
    pub(in crate::output) fn target_bytes(&self) -> usize {
        let target = match self {
            Self::Batch(strategy) => strategy.target_bytes(),
            Self::Custom(strategy) => strategy.target_bytes(),
        };

        target.max(1)
    }

    #[inline]
    pub(in crate::output) fn flush_threshold(&self, pending_bytes: usize) -> usize {
        let threshold = match self {
            Self::Batch(strategy) => strategy.flush_threshold(pending_bytes),
            Self::Custom(strategy) => strategy.flush_threshold(pending_bytes),
        };

        threshold.max(1)
    }

    #[inline]
    pub(in crate::output) fn begin(&mut self, ready: &[usize], queues: &dyn OrderedQueues) {
        match self {
            Self::Batch(strategy) => strategy.begin(ready, queues),
            Self::Custom(strategy) => strategy.begin(ready, queues),
        }
    }

    #[inline]
    pub(in crate::output) fn plan(
        &mut self,
        queues: &dyn OrderedQueues,
        grants: &mut Vec<OutboxGrant>,
    ) -> bool {
        match self {
            Self::Batch(strategy) => strategy.plan(queues, grants),
            Self::Custom(strategy) => strategy.plan(queues, grants),
        }
    }

    #[inline]
    pub(in crate::output) fn exclude(&mut self, outbox: usize) {
        match self {
            Self::Batch(strategy) => strategy.exclude(outbox),
            Self::Custom(strategy) => strategy.exclude(outbox),
        }
    }

    #[inline]
    pub(in crate::output) fn commit(&mut self, queues: &dyn OrderedQueues) {
        match self {
            Self::Batch(strategy) => strategy.commit(queues),
            Self::Custom(strategy) => strategy.commit(queues),
        }
    }

    #[inline]
    pub(in crate::output) fn reset(&mut self) {
        match self {
            Self::Batch(strategy) => strategy.reset(),
            Self::Custom(strategy) => strategy.reset(),
        }
    }
}
