use std::task::{Context, Poll};

use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use crate::codec::Payload;
use crate::exchange::ItemSource;
use crate::keys::EntryId;

pub(crate) trait ExchangeOutput {
    fn poll_stream_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>>;

    fn poll_response_item(
        &self,
        id: EntryId,
        value: &dyn Payload,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Error>>;

    fn poll_available(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>>;
    fn poll_open(&self, id: EntryId, context: &mut Context<'_>) -> Poll<Result<(), Error>>;
    fn cancel_write_wait(&self, id: EntryId);
    fn write_stream(
        &self,
        id: EntryId,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error>;

    fn write_items(&self, id: EntryId, items: &mut dyn ItemSource) -> Result<(), Error>;
}
