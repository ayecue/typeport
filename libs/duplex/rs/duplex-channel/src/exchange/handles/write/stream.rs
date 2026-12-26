use std::borrow::Borrow;
use std::rc::Weak;

use duplex_transport::Error;
use duplex_transport::frame::MessageSegment;

use super::Writer;
use crate::codec::ValueCodec;
use crate::exchange::handles::OutgoingExchange;

pub struct StreamWriter<E, I> {
    writer: Writer,
    is_complete: bool,
    end: ValueCodec<E>,
    item: ValueCodec<I>,
}

impl<E, I> StreamWriter<E, I> {
    pub(crate) fn new(
        exchange: &OutgoingExchange,
        end: ValueCodec<E>,
        item: ValueCodec<I>,
    ) -> Self {
        Self {
            writer: Writer::new(Weak::clone(&exchange.channel), exchange.message),
            is_complete: false,
            end,
            item,
        }
    }

    pub async fn send(&mut self, item: &I) -> Result<(), Error> {
        self.writer
            .write_item(&self.item.encode_payload(item))
            .await
    }

    pub async fn send_all<T: Borrow<I>>(
        &mut self,
        items: impl IntoIterator<Item = T>,
    ) -> Result<(), Error> {
        self.writer.write_all(items, self.item).await
    }

    pub async fn end(mut self, end: &E) -> Result<(), Error> {
        let open_result = self.writer.wait_open().await;

        self.is_complete = true;
        open_result?;

        self.writer
            .write(MessageSegment::MessageEnd, &self.end.encode_payload(end))
    }
}

impl<I> StreamWriter<(), I> {
    pub async fn finish(self) -> Result<(), Error> {
        self.end(&()).await
    }
}

impl<E, I> Drop for StreamWriter<E, I> {
    fn drop(&mut self) {
        if !self.is_complete {
            self.writer.cancel();
        }
    }
}
