use duplex_strategy::{DeliveryError, DeliveryStatus, DeliverySubmission, FrameId};

use super::candidate::Candidate;
use crate::frame::Route;
use crate::output::delivery::registry::DeliveryRegistry;
use crate::output::delivery::storage::{Binding, StoredFrame};

impl DeliveryRegistry {
    pub(in crate::output::delivery) fn prepare_submission(
        &mut self,
        route: Route,
        message: u32,
        submission: DeliverySubmission,
        measure_output_bytes: &impl Fn() -> usize,
    ) -> Result<(Binding, FrameId, Option<FrameId>), DeliveryError> {
        let binding = *self
            .bindings
            .get(&(route, message))
            .filter(|b| b.id == submission.binding)
            .ok_or(DeliveryError::Unavailable)?;
        let mut candidate = Candidate::new(
            &mut self.storage,
            binding.id,
            submission,
            measure_output_bytes,
        );

        self.strategies[binding.owner].submit(submission, &mut candidate)?;

        let (id, previous) = candidate
            .into_decision()
            .ok_or(DeliveryError::Unavailable)?;

        Ok((binding, id, previous))
    }

    pub(in crate::output::delivery) fn commit_submission(
        &mut self,
        binding: Binding,
        route: Route,
        key: u32,
        id: FrameId,
        previous: Option<FrameId>,
        bytes: Vec<u8>,
    ) -> DeliveryStatus {
        self.advances[binding.owner] = None;

        let old = previous.and_then(|id| self.storage.remove(id));

        self.storage.insert(
            id,
            StoredFrame {
                binding,
                route,
                key,
                bytes: bytes.into_boxed_slice(),
                ordered_end: old.and_then(|f| f.ordered_end),
            },
        );

        if previous.is_some() {
            DeliveryStatus::Replaced
        } else {
            DeliveryStatus::Stored
        }
    }

    pub(in crate::output::delivery) fn invalidate(
        &mut self,
        route: Route,
        message: u32,
        key: u32,
    ) -> bool {
        let Some(b) = self.bindings.get(&(route, message)) else {
            return false;
        };
        let Some(id) = self.strategies[b.owner].invalidate(b.id, key) else {
            return false;
        };

        if !self
            .storage
            .find(id)
            .is_some_and(|f| f.binding.id == b.id && f.key == key)
        {
            return false;
        }

        self.advances[b.owner] = None;

        self.storage.remove(id).is_some()
    }
}
