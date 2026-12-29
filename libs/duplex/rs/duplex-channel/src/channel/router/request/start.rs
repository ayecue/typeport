use duplex_transport::frame::Rejection;

use crate::exchange::IncomingExchange;
use crate::keys::EntryId;

pub(in crate::channel) trait RequestStart {
    fn start_request(&self, id: EntryId, reads: bool, refs: u8) -> Option<IncomingExchange>;
    fn reject_request(&self, id: EntryId, rejection: Rejection, refs: u8);
}
