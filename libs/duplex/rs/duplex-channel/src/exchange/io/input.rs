use std::task::{Context, Poll};

use duplex_transport::frame::Rejection;

use crate::exchange::Event;
use crate::keys::EntryId;

pub(crate) trait ExchangeInput {
    fn poll_outcome(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event>;
    fn poll_event(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Event>;
    fn fail_input(&self, id: EntryId, rejection: Rejection);
}
