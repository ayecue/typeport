use std::task::{Context, Poll};

use duplex_core::ErrorCode;

use super::PortSlot;
use super::wake::WakeGuard;
use crate::PortError;

impl PortSlot {
    pub(crate) fn poll_available(&self, cx: &Context<'_>) -> Poll<()> {
        let mut slot = self.lock();

        // A waker stored after closing would only run from a later destructor.
        if slot.is_closed {
            return Poll::Ready(());
        }

        slot.sender_waker = Some(cx.waker().clone());

        if slot.batch.is_none() && !slot.awaiting_ack {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }

    pub(crate) fn try_send(
        &self,
        batch: Vec<u8>,
        on_commit: impl FnOnce(),
    ) -> Result<(), PortError> {
        let mut slot = self.lock();

        if slot.is_closed || slot.is_sealed {
            return Err(PortError::Closed(ErrorCode::ConnectionLoss));
        }

        if slot.batch.is_some() || slot.awaiting_ack {
            return Err(PortError::Rejection(ErrorCode::Overload));
        }

        slot.batch = Some(batch);

        let receiver_waker = slot.receiver_waker.take();

        drop(slot);

        let mut guard = WakeGuard::default();

        guard.run(on_commit);
        if let Some(receiver_waker) = receiver_waker {
            guard.wake(receiver_waker);
        }

        guard.finish();

        Ok(())
    }

    pub(crate) fn poll_receive(&self, cx: &Context<'_>) -> Poll<Option<Vec<u8>>> {
        let mut slot = self.lock();

        if let Some(batch) = slot.batch.take() {
            slot.awaiting_ack = true;

            return Poll::Ready(Some(batch));
        }

        if (slot.is_closed || slot.is_sealed) && !slot.awaiting_ack {
            return Poll::Ready(slot.close_batch.take());
        }

        slot.receiver_waker = Some(cx.waker().clone());

        Poll::Pending
    }

    pub(crate) fn acknowledge(&self) {
        let mut slot = self.lock();

        slot.awaiting_ack = false;

        let sender_waker = slot.sender_waker.take();
        let receiver_waker = slot.receiver_waker.take();

        drop(slot);
        Self::wake_all([sender_waker, receiver_waker]);
    }
}
