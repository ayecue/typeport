use std::any::Any;
use std::time::Duration;

use super::{BindingId, DeliveryError, DeliverySubmission, FrameId, FrameStorage, Selection};

pub const MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;

pub trait Delivery: Any {
    /// Before a submission, Transport advances due strategies through `submission.now` and releases
    /// the bytes of discarded handles. An expired key therefore starts a new slot.
    fn submit(
        &mut self,
        submission: DeliverySubmission,
        storage: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError>;

    fn is_ready(&self) -> bool;
    fn deadline(&self) -> Option<Duration> {
        None
    }

    fn advance(&mut self, _now: Duration, _discard: &mut dyn FnMut(FrameId)) {}
    fn flush(&mut self, binding: BindingId);
    fn invalidate(&mut self, binding: BindingId, key: u32) -> Option<FrameId>;
    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection);
    fn release(&mut self, binding: BindingId);
}

pub trait Strategy: Delivery {
    type Options;
    type Stats;

    fn validate(&self) -> Result<(), DeliveryError> {
        Ok(())
    }

    fn bind(&mut self, binding: BindingId, options: Self::Options) -> Result<usize, DeliveryError>;
    fn stats(&self) -> Self::Stats;
}
