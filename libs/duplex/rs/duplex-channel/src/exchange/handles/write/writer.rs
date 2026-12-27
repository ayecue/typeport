use std::borrow::Borrow;
use std::rc::Weak;

use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use super::iterator::ItemIterator;
use crate::codec::{Payload, ValueCodec};
use crate::exchange::handles::{ExchangeRef, Release};
use crate::exchange::io::ExchangeIo;
use crate::keys::EntryId;

pub(in crate::exchange::handles) struct Writer(ExchangeRef);

impl Writer {
    pub(in crate::exchange::handles) fn new(channel: Weak<dyn ExchangeIo>, id: EntryId) -> Self {
        Self(ExchangeRef::new(channel, id, Release::Output))
    }

    pub(in crate::exchange::handles) fn write_item<T>(
        &self,
        codec: &ValueCodec<T>,
        value: &T,
    ) -> impl Future<Output = Result<(), Error>> {
        self.0.wait_for_output(move |channel, id, context| {
            channel.poll_stream_item(id, &codec.encode_payload(value), context)
        })
    }

    pub(in crate::exchange::handles) async fn wait_open(&self) -> Result<(), Error> {
        self.0
            .wait_for_output(|channel, id, context| channel.poll_open(id, context))
            .await
    }

    pub(in crate::exchange::handles) fn write(
        &self,
        segment: MessageSegment,
        value: &dyn Payload,
    ) -> Result<(), Error> {
        self.0
            .try_output(|channel, id| channel.write_stream(id, segment, value))
    }

    pub(in crate::exchange::handles) fn cancel(&self) {
        self.0
            .run_lifetime(|channel, id| channel.cancel_message(id));
    }

    pub(in crate::exchange::handles) async fn write_all<I, T: Borrow<I>>(
        &self,
        items: impl IntoIterator<Item = T>,
        codec: ValueCodec<I>,
    ) -> Result<(), Error> {
        let mut batch = ItemIterator::new(items.into_iter().fuse().peekable(), codec);

        while batch.has_next() {
            self.0
                .wait_for_output(|channel, id, context| channel.poll_available(id, context))
                .await?;
            self.0
                .try_output(|channel, id| channel.write_items(id, &mut batch))?;
        }

        Ok(())
    }
}
