use std::rc::Weak;

pub(crate) trait Resume {
    fn is_pending(&self, epoch: u64) -> bool;
    fn resume_attempt(&self, epoch: u64);
    fn cancel_output(&self, epoch: u64);
}

/// A one-shot wakeup bound to an endpoint and claimed input, independent of message IDs.
pub struct Completion {
    pub(crate) endpoint: Weak<dyn Resume>,
    pub(crate) epoch: u64,
}

impl Completion {
    pub fn is_current(&self) -> bool {
        self.endpoint
            .upgrade()
            .is_some_and(|endpoint| endpoint.is_pending(self.epoch))
    }

    /// Discards a control that still waits for capacity and that the claim supersedes.
    pub fn cancel_output(&self) {
        if let Some(endpoint) = self.endpoint.upgrade() {
            endpoint.cancel_output(self.epoch);
        }
    }

    pub fn resume(self) {
        if let Some(endpoint) = self.endpoint.upgrade() {
            endpoint.resume_attempt(self.epoch);
        }
    }
}
