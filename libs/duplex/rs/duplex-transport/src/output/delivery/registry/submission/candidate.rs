use duplex_strategy::{BindingId, DeliveryError, DeliverySubmission, FrameId, FrameStorage};

use crate::output::delivery::storage::Storage;
use crate::output::ordered::MAX_BUFFERED_BYTES;

pub(super) struct Candidate<'a> {
    storage: &'a mut Storage,
    binding: BindingId,
    submission: DeliverySubmission,
    measure_output_bytes: &'a dyn Fn() -> usize,
    decision: Option<(FrameId, Option<FrameId>)>,
}

impl<'a> Candidate<'a> {
    pub(super) fn new(
        storage: &'a mut Storage,
        binding: BindingId,
        submission: DeliverySubmission,
        measure_output_bytes: &'a dyn Fn() -> usize,
    ) -> Self {
        Self {
            storage,
            binding,
            submission,
            measure_output_bytes,
            decision: None,
        }
    }

    pub(super) fn into_decision(self) -> Option<(FrameId, Option<FrameId>)> {
        self.decision
    }
}

impl FrameStorage for Candidate<'_> {
    fn store(&mut self, previous: Option<FrameId>) -> Result<FrameId, DeliveryError> {
        if self.decision.is_some() {
            return Err(DeliveryError::Unavailable);
        }

        let old = if let Some(id) = previous {
            let frame = self.storage.find(id).ok_or(DeliveryError::Unavailable)?;

            if frame.binding.id != self.binding || frame.key != self.submission.key {
                return Err(DeliveryError::Unavailable);
            }

            frame.bytes.len()
        } else {
            0
        };
        let growth = self.submission.bytes.saturating_sub(old);
        let strategy_bytes = self.storage.bytes().saturating_add(growth);

        if growth > 0
            && (strategy_bytes >= MAX_BUFFERED_BYTES
                || strategy_bytes.saturating_add((self.measure_output_bytes)())
                    > MAX_BUFFERED_BYTES)
        {
            return Err(DeliveryError::Overload);
        }

        let id = FrameId::allocate()?;

        self.decision = Some((id, previous));

        Ok(id)
    }
}
