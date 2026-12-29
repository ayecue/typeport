use std::task::{Context, Poll};

use crate::slot::PortSlot;

/// Observes acknowledgments without extending the sender's lifetime.
pub struct OutputStatus(pub(super) PortSlot);

impl OutputStatus {
    pub fn poll_available(&self, cx: &Context<'_>) -> Poll<()> {
        self.0.poll_available(cx)
    }
}
