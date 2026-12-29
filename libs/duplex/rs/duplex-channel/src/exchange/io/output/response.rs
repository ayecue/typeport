use std::task::{Context, Poll};

use duplex_transport::Error;
use duplex_transport::frame::{MessageSegment, Rejection};

use crate::codec::Payload;
use crate::keys::EntryId;

pub(crate) trait ResponseOutput {
    fn poll_response_capacity(
        &self,
        id: EntryId,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>>;

    fn prepare_response_write(&self, id: EntryId) -> bool;
    fn defer_response(&self, id: EntryId, write: Box<dyn FnOnce()>);
    fn respond(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error>;

    fn finish_response(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error>;

    fn reject(&self, id: EntryId, rejection: Rejection);
}
