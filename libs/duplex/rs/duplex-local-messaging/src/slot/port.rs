use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Waker};

use super::state::SlotState;
use super::wake::WakeGuard;

#[derive(Clone, Default)]
pub(crate) struct PortSlot(Arc<Mutex<SlotState>>);

impl PortSlot {
    pub(super) fn lock(&self) -> MutexGuard<'_, SlotState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn wake_all(wakers: [Option<Waker>; 2]) {
        let mut guard = WakeGuard::default();

        for waker in wakers.into_iter().flatten() {
            guard.wake(waker);
        }

        guard.finish();
    }

    pub(crate) fn close_receiver(&self) {
        let mut slot = self.lock();

        slot.is_closed = true;
        slot.batch = None;
        slot.close_batch = None;
        slot.awaiting_ack = false;

        let receiver_waker = slot.receiver_waker.take();
        let sender_waker = slot.sender_waker.take();

        drop(slot);
        Self::wake_all([receiver_waker, sender_waker]);
    }

    pub(crate) fn close_sender(&self, close_batch: Option<Vec<u8>>) {
        let mut slot = self.lock();

        if slot.is_closed {
            return;
        }

        slot.is_closed = true;
        slot.close_batch = close_batch;

        let receiver_waker = slot.receiver_waker.take();
        // The relay can be waiting on this slot even when no batch is pending.
        let sender_waker = slot.sender_waker.take();

        drop(slot);
        Self::wake_all([sender_waker, receiver_waker]);
    }

    pub(crate) fn seal(&self) {
        let waker = {
            let mut slot = self.lock();

            slot.is_sealed = true;

            slot.receiver_waker.take()
        };

        if let Some(waker) = waker {
            waker.wake();
        }
    }

    pub(crate) fn has_pending(&self) -> bool {
        let slot = self.lock();

        slot.batch.is_some() || slot.awaiting_ack
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.lock().is_closed
    }

    pub(crate) fn register(&self, context: &Context<'_>) {
        self.lock().receiver_waker = Some(context.waker().clone());
    }
}
