use std::future::poll_fn;

use duplex_core::ErrorCode;

use crate::PortError;
use crate::slot::PortSlot;

pub struct PortSender(PortSlot);

impl PortSender {
    pub(super) fn new(slot: PortSlot) -> Self {
        Self(slot)
    }

    /// Waits for the previous batch's acknowledgement. Cancelling a pending send submits no data.
    pub async fn send(&mut self, batch: &[u8]) -> Result<(), PortError> {
        poll_fn(|cx| self.0.poll_available(cx)).await;

        self.0.try_send(batch.to_vec(), || {})
    }

    /// Confirms local consumption only.
    pub async fn flush(&mut self) -> Result<(), PortError> {
        poll_fn(|cx| self.0.poll_available(cx)).await;
        if self.0.is_closed() {
            return Err(PortError::Closed(ErrorCode::ConnectionLoss));
        }

        Ok(())
    }
}

impl Drop for PortSender {
    fn drop(&mut self) {
        self.0.close_sender(None);
    }
}
