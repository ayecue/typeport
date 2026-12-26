use duplex_core::definition::ErrorCode;

use crate::codec::Body;
use crate::exchange::store::{Arrival, Entry, ExchangeStore, Notification};
use crate::keys::{EntryId, NotificationId};

pub(crate) struct DispatchStart<H> {
    pub(crate) type_id: u32,
    pub(crate) body: Body,
    pub(crate) handler: H,
    pub(crate) refs: u8,
    pub(crate) reads: bool,
}

impl ExchangeStore {
    pub(crate) fn accept_notification(
        &self,
        incoming_limit: usize,
        notification: Notification,
    ) -> Option<NotificationId> {
        let mut store = self.inner.borrow_mut();

        if !store.input_budget.has_capacity(incoming_limit) {
            return None;
        }

        store.input_budget.reserve_notification_slot();

        Some(store.notifications.insert(notification))
    }

    pub(crate) fn take_notification(&self, id: NotificationId) -> Option<Notification> {
        let mut store = self.inner.borrow_mut();

        store.input_budget.release_input_slot();

        store.notifications.remove(id)
    }

    pub(crate) fn accept_request(
        &self,
        exchange_id: u32,
        incoming_limit: usize,
        mut entry: Entry,
    ) -> Arrival {
        let mut store = self.inner.borrow_mut();

        if store.ids.contains_inbound(exchange_id) {
            return Arrival::Duplicate;
        }

        if !store.input_budget.has_capacity(incoming_limit) {
            return Arrival::Full;
        }

        entry.set_exchange_id(exchange_id);

        let id = store.slots.insert(entry);

        store.ids.insert_inbound(exchange_id, id);
        store.input_budget.reserve_request_slot();

        Arrival::New(id)
    }

    pub(crate) fn begin_dispatch<H>(
        &self,
        id: EntryId,
        active_limit: usize,
        find_handler: impl FnOnce(u32) -> Option<(H, u8)>,
    ) -> Option<Result<DispatchStart<H>, ErrorCode>> {
        let mut store = self.inner.borrow_mut();

        store.input_budget.release_input_slot();

        if store
            .input_budget
            .active_response_count(store.ids.inbound_count())
            >= active_limit
        {
            return Some(Err(ErrorCode::Overload));
        }

        let (type_id, body) = store.slots.get_mut(id)?.begin_inbound_dispatch()?;

        store.input_budget.begin_request();

        let Some((handler, refs)) = find_handler(type_id) else {
            return Some(Err(ErrorCode::UnhandledMessage));
        };

        let entry = store.slots.get_mut(id)?;

        entry.add_refs(refs);

        let reads = entry.has_input();

        Some(Ok(DispatchStart {
            type_id,
            body,
            handler,
            refs,
            reads,
        }))
    }
}
