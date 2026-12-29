use crate::keys::EntryId;

pub(crate) trait ExchangeLifetime {
    fn release(&self, id: EntryId);
    fn release_input(&self, id: EntryId);
    fn release_output(&self, id: EntryId);
    fn cancel_message(&self, id: EntryId);
    fn is_complete(&self, id: EntryId) -> bool;
}
