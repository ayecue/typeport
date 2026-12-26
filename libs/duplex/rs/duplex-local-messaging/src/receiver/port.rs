use std::future::poll_fn;

use super::ReceivedBatch;
use crate::slot::PortSlot;

pub struct PortReceiver(PortSlot);

impl PortReceiver {
    pub(crate) fn new(slot: PortSlot) -> Self {
        Self(slot)
    }

    pub(super) fn slot(&self) -> PortSlot {
        self.0.clone()
    }

    pub async fn receive(&mut self) -> Option<Vec<u8>> {
        let batch = poll_fn(|cx| self.0.poll_receive(cx)).await;

        self.0.acknowledge();

        batch
    }

    /// Dropping the batch before acknowledgement closes this direction.
    pub async fn receive_pending(&mut self) -> Option<ReceivedBatch<'_>> {
        let bytes = poll_fn(|cx| self.0.poll_receive(cx)).await?;

        Some(ReceivedBatch::new(self, bytes))
    }
}

impl Drop for PortReceiver {
    fn drop(&mut self) {
        self.0.close_receiver();
    }
}
