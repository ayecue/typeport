use std::cell::RefCell;
use std::task::{Context, Poll, Waker};

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::endpoint::Teardown;

use super::StoreData;
use crate::exchange::Event;
use crate::exchange::store::entry::Entry;
use crate::keys::EntryId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CancelState {
    BeforeDispatch,
    InFlight,
}

#[derive(Clone, Copy)]
pub(crate) struct HandleView<'a> {
    inner: &'a RefCell<StoreData>,
}

impl<'a> HandleView<'a> {
    pub(in crate::exchange::store) fn new(inner: &'a RefCell<StoreData>) -> Self {
        Self { inner }
    }

    pub(crate) fn is_active(self, id: EntryId) -> bool {
        self.inner
            .borrow()
            .slots
            .get(id)
            .is_some_and(Entry::is_active)
    }

    pub(crate) fn is_outbound(self, id: EntryId) -> Option<bool> {
        Some(self.inner.borrow().slots.get(id)?.is_outbound())
    }

    pub(crate) fn exchange_id(self, id: EntryId) -> Option<u32> {
        Some(self.inner.borrow().slots.get(id)?.exchange_id())
    }

    pub(crate) fn poll_outcome(self, id: EntryId, context: &mut Context<'_>) -> Poll<Event> {
        let mut store = self.inner.borrow_mut();
        let Some(entry) = store.slots.get_mut(id) else {
            return Poll::Ready(Event::Error(Error::ChannelEnd(ErrorCode::ClosedChannel)));
        };
        let outcome = entry.poll_outcome(context);

        if outcome.is_ready() {
            entry.release_refs(1);
            if entry.is_removable() {
                store.slots.remove(id);
            }
        }

        outcome
    }

    pub(crate) fn settle_immediate(self, id: EntryId, event: Event, stream_error: &Error) {
        let wakeups = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return;
            };

            if !entry.accepts_response() {
                return;
            }

            let wakeups = entry.settlement().handle_event(event, stream_error);

            store.finish_outbound(id);

            wakeups
        };

        wakeups.wake();
    }

    pub(crate) fn queue_settlement(self, id: EntryId, event: Event, stream_error: &Error) -> bool {
        self.inner
            .borrow_mut()
            .slots
            .get_mut(id)
            .is_some_and(|entry| entry.settlement().receive_response(event, stream_error))
    }

    pub(crate) fn deliver_response_item(self, id: EntryId) -> Option<bool> {
        let (has_error, waker) = self
            .inner
            .borrow_mut()
            .slots
            .get_mut(id)?
            .deliver_response_item()?;

        if let Some(waker) = waker {
            waker.wake();
        }

        Some(has_error)
    }

    pub(crate) fn settle_response(self, id: EntryId) {
        let wakeups = {
            let mut store = self.inner.borrow_mut();
            let Some(entry) = store.slots.get_mut(id) else {
                return;
            };
            let wakeups = entry.settlement().deliver_response();

            store.finish_outbound(id);

            wakeups
        };

        wakeups.wake();
    }

    pub(crate) fn outbound_cancel_state(self, id: EntryId) -> Option<CancelState> {
        self.inner.borrow().slots.get(id)?.outbound_cancel_state()
    }

    pub(crate) fn apply_outbound_cancel(
        self,
        id: EntryId,
        error: &Error,
        prior_state: CancelState,
        waits: bool,
    ) -> Option<u32> {
        let (exchange_id, wakeups) = {
            let mut store = self.inner.borrow_mut();
            let entry = store.slots.get_mut(id)?;

            if entry.outbound_cancel_state() != Some(prior_state) {
                return None;
            }

            let wakeups = entry.settlement().fail_stream_and_emit(error, waits);
            let exchange_id = entry.exchange_id();

            if prior_state == CancelState::BeforeDispatch {
                store.message_queue.decrement();
            }

            if !waits {
                store.release_from_outbound(id);
                store.try_remove(id);
            }

            (exchange_id, wakeups)
        };

        wakeups.wake();

        Some(exchange_id)
    }

    pub(crate) fn begin_inbound_rejection(self, id: EntryId) -> Option<(ConnectionId, u32)> {
        let mut store = self.inner.borrow_mut();
        let entry = store.slots.get_mut(id)?;
        let ready = entry.is_ready();
        let target = entry.begin_rejection()?;

        if ready {
            store.input_budget.cancel_ready_request();
        }

        Some(target)
    }

    pub(crate) fn finish_inbound(self, id: EntryId, error: &Error, release: bool) {
        let wakeups = self.inner.borrow_mut().try_finish(id, error, release);

        wakeups.wake();
    }

    pub(crate) fn release(self, id: EntryId) {
        self.inner.borrow_mut().release_by(id, 1);
    }

    pub(crate) fn release_by(self, id: EntryId, refs: u8) {
        self.inner.borrow_mut().release_by(id, refs);
    }

    pub(crate) fn release_input(self, id: EntryId) {
        let mut store = self.inner.borrow_mut();

        if let Some(entry) = store.slots.get_mut(id) {
            entry.clear_input();
            store.release_by(id, 1);
        }
    }

    pub(crate) fn release_output(self, id: EntryId) {
        let mut store = self.inner.borrow_mut();

        if let Some(entry) = store.slots.get_mut(id) {
            entry.clear_output();
            store.release_by(id, 1);
        }
    }

    pub(crate) fn cancel_inbound(self, reason: &Error) {
        let wakers = {
            let mut store = self.inner.borrow_mut();
            let ids: Vec<_> = store.ids.inbound_ids().collect();
            let mut wakers = Vec::new();

            for id in ids {
                store.try_finish(id, reason, false).extend_into(&mut wakers);
            }

            wakers
        };

        Self::wake_all(wakers);
    }

    pub(crate) fn release_all(self, reason: &Error) {
        let wakers = {
            let mut store = self.inner.borrow_mut();
            let mut wakers = Vec::new();

            store.notifications.clear();
            for (_, entry) in &mut store.slots {
                entry.release_on_end(reason).extend_into(&mut wakers);
            }

            store.ids.drain_all();
            store.message_queue.clear();
            store.input_budget.clear_ready();
            store
                .slots
                .retain(|_, entry| !entry.is_removable() && !entry.is_notification());

            wakers
        };

        Self::wake_all(wakers);
    }

    fn wake_all(wakers: Vec<Waker>) {
        let mut teardown = Teardown::default();

        for waker in wakers {
            teardown.run(|| waker.wake());
        }

        teardown.finish();
    }
}
