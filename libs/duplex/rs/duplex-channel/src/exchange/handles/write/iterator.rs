use std::borrow::Borrow;
use std::iter::Peekable;

use duplex_transport::Error;

use crate::codec::{Payload, ValueCodec};
use crate::exchange::ItemSource;

pub(super) struct ItemIterator<I, J: Iterator> {
    items: Peekable<J>,
    codec: ValueCodec<I>,
}

impl<I, J: Iterator> ItemIterator<I, J> {
    pub(super) fn new(items: Peekable<J>, codec: ValueCodec<I>) -> Self {
        Self { items, codec }
    }

    pub(super) fn has_next(&mut self) -> bool {
        self.items.peek().is_some()
    }
}

impl<I, T: Borrow<I>, J: Iterator<Item = T>> ItemSource for ItemIterator<I, J> {
    fn write_next(
        &mut self,
        write: &mut dyn FnMut(&dyn Payload) -> Result<(), Error>,
    ) -> Option<Result<(), Error>> {
        let item = self.items.next()?;

        Some(write(&self.codec.encode_payload(item.borrow())))
    }

    fn peek_write(
        &mut self,
        write: &mut dyn FnMut(&dyn Payload) -> Result<(), Error>,
    ) -> Option<Result<(), Error>> {
        let item = self.items.peek()?;

        Some(write(&self.codec.encode_payload(item.borrow())))
    }

    fn advance(&mut self) {
        let _ = self.items.next();
    }
}
