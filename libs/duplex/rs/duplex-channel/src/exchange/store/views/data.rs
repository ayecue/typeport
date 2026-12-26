use duplex_transport::Error;
use slotmap::SlotMap;

use crate::exchange::store::entry::{Entry, EntryWakerSet};
use crate::exchange::store::ids::ExchangeIds;
use crate::exchange::store::limits::InputBudget;
use crate::exchange::store::notification::Notification;
use crate::exchange::store::queue::MessageQueue;
use crate::exchange::store::state::QueuedMessage;
use crate::keys::{EntryId, NotificationId};

#[derive(Default)]
pub(in crate::exchange::store) struct StoreData {
    pub(in crate::exchange::store) slots: SlotMap<EntryId, Entry>,
    pub(in crate::exchange::store) ids: ExchangeIds,
    pub(in crate::exchange::store) input_budget: InputBudget,
    pub(in crate::exchange::store) message_queue: MessageQueue,
    pub(in crate::exchange::store) notifications: SlotMap<NotificationId, Notification>,
}

impl StoreData {
    pub(in crate::exchange::store) fn find_response_target(
        &self,
        exchange_id: u32,
    ) -> Option<EntryId> {
        let id = self.ids.find_outbound(exchange_id)?;

        self.slots.get(id)?.accepts_response().then_some(id)
    }

    pub(in crate::exchange::store) fn take_pending_body(
        &mut self,
        id: EntryId,
    ) -> Option<(u32, Option<u32>, QueuedMessage)> {
        let entry = self.slots.get_mut(id)?;

        if let Some((type_id, exchange_id, message)) = entry.dequeue_outbound() {
            return Some((type_id, Some(exchange_id), message));
        }

        if !entry.is_notification() {
            return None;
        }

        let entry = self.slots.remove(id)?;
        let (type_id, message) = entry.into_notification()?;

        Some((type_id, None, message))
    }

    pub(in crate::exchange::store) fn release_from_outbound(&mut self, id: EntryId) {
        let Some(exchange_id) = self
            .slots
            .get(id)
            .filter(|entry| entry.is_outbound())
            .map(Entry::exchange_id)
        else {
            return;
        };

        self.ids.release_outbound(exchange_id, id);
    }

    pub(in crate::exchange::store) fn try_finish(
        &mut self,
        id: EntryId,
        error: &Error,
        release: bool,
    ) -> EntryWakerSet {
        let Some(entry) = self.slots.get_mut(id) else {
            return EntryWakerSet::default();
        };
        let exchange_id = entry.exchange_id();

        if entry.is_ready() {
            self.input_budget.cancel_ready_request();
        }

        let wakeups = entry.fail(error);

        if release {
            entry.release_refs(1);
        }

        let removable = entry.is_removable();

        self.ids.remove_inbound(exchange_id, id);
        if removable {
            self.slots.remove(id);
        }

        wakeups
    }

    pub(in crate::exchange::store) fn finish_outbound(&mut self, id: EntryId) {
        let Some(entry) = self.slots.get_mut(id) else {
            return;
        };
        let exchange_id = entry.is_outbound().then_some(entry.exchange_id());
        let removable = entry.is_removable();

        if let Some(exchange_id) = exchange_id {
            self.ids.release_outbound(exchange_id, id);
        }

        if removable {
            self.slots.remove(id);
        }
    }

    pub(in crate::exchange::store) fn try_remove(&mut self, id: EntryId) {
        if self.slots.get(id).is_some_and(Entry::is_removable) {
            self.slots.remove(id);
        }
    }

    pub(in crate::exchange::store) fn release_by(&mut self, id: EntryId, refs: u8) {
        let Some(entry) = self.slots.get_mut(id) else {
            return;
        };

        entry.release_refs(refs);
        if entry.is_removable() {
            self.slots.remove(id);
        }
    }
}
