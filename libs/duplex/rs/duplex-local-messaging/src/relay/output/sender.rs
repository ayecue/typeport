use super::OutputStatus;
use crate::PortError;
use crate::slot::PortSlot;

pub struct RelaySender(pub(in crate::relay) PortSlot);

impl RelaySender {
    #[must_use]
    pub fn status(&self) -> OutputStatus {
        OutputStatus(self.0.clone())
    }

    /// Publish the commit before waking a receiver that can reenter the relay.
    pub fn try_send(&self, batch: Vec<u8>, on_commit: impl FnOnce()) -> Result<(), PortError> {
        self.0.try_send(batch, on_commit)
    }

    /// The peer receives the close batch once, after acknowledging any outstanding data.
    pub fn close(&self, close_batch: Vec<u8>) {
        self.0.close_sender(Some(close_batch));
    }
}

impl Drop for RelaySender {
    fn drop(&mut self) {
        self.0.close_sender(None);
    }
}
