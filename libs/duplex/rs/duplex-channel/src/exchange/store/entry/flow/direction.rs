use crate::exchange::store::entry::Entry;
use crate::exchange::store::flow::Flow;
use crate::exchange::store::state::QueuedMessage;

impl Entry {
    pub(in crate::exchange::store) fn is_outbound(&self) -> bool {
        matches!(self.flow, Flow::Outbound(_))
    }

    pub(in crate::exchange::store) fn is_notification(&self) -> bool {
        matches!(self.flow, Flow::Notification(_))
    }

    pub(in crate::exchange::store) fn into_notification(self) -> Option<(u32, QueuedMessage)> {
        match self.flow {
            Flow::Notification(message) => Some((self.type_id, message)),
            _ => None,
        }
    }
}
