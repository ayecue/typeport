use std::rc::Weak;

use duplex_core::definition::ErrorCode;
use duplex_transport::frame::MessageSegment;

use super::ResponseState;
use crate::codec::StreamCodec;
use crate::exchange::handles::IncomingExchange;
use crate::exchange::handles::write::{ItemWriter, Writer};

pub struct StreamResponder<S, E, I, F = std::convert::Infallible> {
    response_state: ResponseState,
    response: Writer,
    codec: StreamCodec<S, E, I, F>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a responder consumes the values it sends"
)]
impl<S, E, I, F> StreamResponder<S, E, I, F> {
    pub(crate) fn new(exchange: &IncomingExchange, codec: StreamCodec<S, E, I, F>) -> Self {
        Self {
            response_state: ResponseState::new(exchange),
            response: Writer::new(Weak::clone(&exchange.channel), exchange.message),
            codec,
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.response_state.is_complete()
    }

    pub fn start(self, start: S) -> ItemWriter<E, I, F> {
        let Self {
            response_state,
            response,
            codec,
        } = self;
        let failure = response_state
            .write_segment(
                MessageSegment::ResponseStart,
                &codec.start.encode_payload(&start),
            )
            .err();

        ItemWriter::new(
            response_state,
            response,
            failure,
            codec.end,
            codec.item,
            codec.failure,
        )
    }

    pub fn fail(self, failure: F)
    where
        F: 'static,
    {
        self.response_state
            .submit_response(MessageSegment::Failure, self.codec.failure, failure);
    }

    pub(crate) fn reject(mut self, code: ErrorCode) {
        self.response_state.reject(code);
    }
}

impl<E, I, F> StreamResponder<(), E, I, F> {
    pub fn start_items(self) -> ItemWriter<E, I, F> {
        self.start(())
    }
}
