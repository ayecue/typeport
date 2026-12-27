use std::time::Duration;

use duplex_strategy::{
    BindingId, Delivery, DeliveryError, DeliverySubmission, FrameId, FrameStorage, Selection,
    Strategy,
};

use crate::limits::{SnapshotLimits, SnapshotOptions};
use crate::policy::{DeliveryPolicy, Update};
use crate::stats::SnapshotStats;
use crate::store::Store;

pub struct SnapshotStrategy {
    policy: DeliveryPolicy,
    limits: SnapshotLimits,
    store: Store,
}

impl SnapshotStrategy {
    pub fn new(limits: SnapshotLimits) -> Self {
        Self::with_policy(limits, Update::propose)
    }

    pub fn with_policy(limits: SnapshotLimits, policy: DeliveryPolicy) -> Self {
        Self {
            policy,
            limits,
            store: Store::default(),
        }
    }
}

impl Strategy for SnapshotStrategy {
    type Options = SnapshotOptions;
    type Stats = SnapshotStats;

    fn validate(&self) -> Result<(), DeliveryError> {
        self.limits
            .is_valid()
            .then_some(())
            .ok_or(DeliveryError::Unavailable)
    }

    fn stats(&self) -> SnapshotStats {
        self.store.stats()
    }

    fn bind(&mut self, id: BindingId, options: SnapshotOptions) -> Result<usize, DeliveryError> {
        if self.store.contains_binding(id) || !self.limits.accepts(options) {
            return Err(DeliveryError::Unavailable);
        }

        self.store.add_binding(id, options);

        Ok(options.limits.update_bytes)
    }
}

impl Delivery for SnapshotStrategy {
    fn is_ready(&self) -> bool {
        self.store.is_ready()
    }

    fn deadline(&self) -> Option<Duration> {
        self.store.deadline()
    }

    fn submit(
        &mut self,
        submission: DeliverySubmission,
        storage: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        let update = self
            .store
            .describe(submission)
            .ok_or(DeliveryError::Unavailable)?;
        let proposal = (self.policy)(update);

        self.store
            .apply(submission.binding, &update, proposal, self.limits, storage)
    }

    fn advance(&mut self, now: Duration, discard: &mut dyn FnMut(FrameId)) {
        self.store.advance(now, discard);
    }

    fn flush(&mut self, id: BindingId) {
        self.store.flush(id);
    }

    fn invalidate(&mut self, id: BindingId, key: u32) -> Option<FrameId> {
        self.store.invalidate(id, key)
    }

    fn release(&mut self, id: BindingId) {
        self.store.release(id);
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        self.store.select(include);
    }
}
