use std::rc::Weak;
use std::task::{Context, Poll};

use duplex_transport::Error;
use duplex_transport::frame::Rejection;

use crate::codec::{Body, ValueCodec};
use crate::exchange::Event;
use crate::exchange::handles::{ExchangeRef, Release};
use crate::exchange::io::ExchangeIo;
use crate::keys::EntryId;

pub(super) struct Reader(ExchangeRef);

impl Reader {
    pub(super) fn new(channel: Weak<dyn ExchangeIo>, id: EntryId) -> Self {
        Self(ExchangeRef::new(channel, id, Release::Input))
    }

    pub(super) fn poll_next(&self, context: &mut Context<'_>) -> Poll<Event> {
        self.0
            .poll_input(|channel, id| channel.poll_event(id, context), Event::Error)
    }

    pub(super) fn cancel(&self) {
        self.0
            .run_lifetime(|channel, id| channel.cancel_message(id));
    }

    pub(super) fn decode<T>(&self, body: &Body, codec: ValueCodec<T>) -> Result<T, Error> {
        let value = body.decode(codec);

        if let Err(error) = &value {
            self.0
                .run_input(|channel, id| channel.fail_input(id, Rejection::from_error(error)));
        }

        value
    }
}
