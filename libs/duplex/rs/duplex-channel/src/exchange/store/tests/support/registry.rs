use std::task::{Context, Poll, Waker};

use duplex_transport::{Bundle, Error};

use crate::codec::PendingBody;
use crate::exchange::store::QueuedMessage;
use crate::exchange::{Event, ExchangeStore};
use crate::keys::EntryId;

impl ExchangeStore {
    pub(super) fn item_count(&self, id: EntryId, stream: usize) -> Option<u32> {
        Some(self.inner.borrow().slots.get(id)?.count_items(stream))
    }
}

pub(super) struct StoreFixture;

impl StoreFixture {
    #[expect(clippy::unnecessary_wraps)]
    fn transcode(_bytes: &[u8], _writer: &mut typecast_binary::BinaryWriter) -> Result<(), Error> {
        Ok(())
    }

    pub(super) fn create_message() -> QueuedMessage {
        QueuedMessage {
            body: PendingBody {
                body: Vec::new(),
                since: 0,
                transcode: Self::transcode,
            },
            bundle: Bundle::default(),
        }
    }

    pub(super) fn poll_outcome(store: &ExchangeStore, id: EntryId) -> Poll<Event> {
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);

        store.handles().poll_outcome(id, &mut context)
    }
}
