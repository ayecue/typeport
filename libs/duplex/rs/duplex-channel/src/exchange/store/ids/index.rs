use super::local::LocalIds;
use super::table::IdTable;
use crate::keys::EntryId;

#[derive(Default)]
pub(in crate::exchange::store) struct ExchangeIds {
    inbound: IdTable<EntryId>,
    outbound: IdTable<EntryId>,
    id_pool: LocalIds,
}

impl ExchangeIds {
    pub(in crate::exchange::store) fn find_inbound(&self, exchange_id: u32) -> Option<EntryId> {
        self.inbound.find(exchange_id).copied()
    }

    pub(in crate::exchange::store) fn find_outbound(&self, exchange_id: u32) -> Option<EntryId> {
        self.outbound.find(exchange_id).copied()
    }

    pub(in crate::exchange::store) fn contains_inbound(&self, exchange_id: u32) -> bool {
        self.inbound.find(exchange_id).is_some()
    }

    pub(in crate::exchange::store) fn insert_inbound(&mut self, exchange_id: u32, id: EntryId) {
        self.inbound.insert(exchange_id, id);
    }

    pub(in crate::exchange::store) fn remove_inbound(&mut self, exchange_id: u32, owner: EntryId) {
        self.inbound.remove_if(exchange_id, |&entry| entry == owner);
    }

    pub(in crate::exchange::store) fn inbound_count(&self) -> usize {
        self.inbound.len()
    }

    pub(in crate::exchange::store) fn inbound_ids(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.inbound.iter().map(|(_, &id)| id)
    }

    pub(in crate::exchange::store) fn outbound_count(&self) -> usize {
        self.outbound.len()
    }

    pub(in crate::exchange::store) fn can_reserve_outbound(&self, pending_limit: usize) -> bool {
        self.outbound.len() < pending_limit
    }

    pub(in crate::exchange::store) fn allocate_outbound(&mut self) -> u32 {
        self.id_pool.take()
    }

    pub(in crate::exchange::store) fn insert_outbound(&mut self, exchange_id: u32, id: EntryId) {
        self.outbound.insert(exchange_id, id);
    }

    pub(in crate::exchange::store) fn release_outbound(
        &mut self,
        exchange_id: u32,
        owner: EntryId,
    ) {
        if self
            .outbound
            .remove_if(exchange_id, |&entry| entry == owner)
            .is_some()
        {
            self.id_pool.release(exchange_id);
        }
    }

    pub(in crate::exchange::store) fn drain_all(&mut self) {
        self.inbound.drain();

        let mut message_ids: Vec<u32> = self
            .outbound
            .iter()
            .map(|(exchange_id, _)| exchange_id)
            .collect();

        message_ids.sort_unstable();
        self.outbound.drain();
        for exchange_id in message_ids {
            self.id_pool.release(exchange_id);
        }
    }
}
