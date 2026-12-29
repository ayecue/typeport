use super::Bundle;

/// Scheduling grant emitted by an ordered strategy for one route in the next batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboxGrant {
    pub outbox: usize,
    pub bundle: Bundle,
    pub byte_budget: usize,
    pub fragment_size: usize,
    pub min_fragment: usize,
    pub max_frames: Option<usize>,
}

impl OutboxGrant {
    #[must_use]
    pub fn budget(
        outbox: usize,
        bundle: Bundle,
        byte_budget: usize,
        fragment_size: usize,
        min_fragment: usize,
    ) -> Self {
        Self {
            outbox,
            bundle,
            byte_budget,
            fragment_size,
            min_fragment,
            max_frames: None,
        }
    }

    #[must_use]
    pub fn single_frame(outbox: usize, bundle: Bundle, fragment_size: usize) -> Self {
        Self {
            outbox,
            bundle,
            byte_budget: fragment_size,
            fragment_size,
            min_fragment: fragment_size,
            max_frames: Some(1),
        }
    }
}
