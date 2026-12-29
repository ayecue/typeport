use std::fmt::Debug;

use duplex_core::definition::ErrorCode;
use duplex_core::{ExchangeShape, Message};
use typecast_core::{Codec, ValidatedDecode, ValidatedEncode};

use super::{ExchangeCodec, TypeMarker};
use crate::binding::Exchange;
use crate::codec::StreamCodec;
use crate::exchange::{IncomingExchange, OutgoingExchange, ResponseStream, StreamResponder};

#[doc(hidden)]
pub struct StreamResponse<S, E, I, F = std::convert::Infallible>(TypeMarker<(S, E, I, F)>);

impl<S: 'static, E: 'static, I: 'static, F: 'static> ExchangeShape for StreamResponse<S, E, I, F> {
    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = true;
}

impl<S: 'static, E: 'static, I: 'static, F: Debug + 'static> Exchange
    for StreamResponse<S, E, I, F>
{
    type Handle = ResponseStream<S, E, I, F>;
    type Responder = StreamResponder<S, E, I, F>;

    const RESPONDER_REFS: u8 = 2;
    const SENT_REFS: u8 = 1;

    fn reject(responder: Self::Responder, code: ErrorCode) {
        responder.reject(code);
    }
}

impl<S, E, I, F, C: Codec> ExchangeCodec<C> for StreamResponse<S, E, I, F>
where
    S: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    E: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    I: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    F: ValidatedEncode<C> + ValidatedDecode<C> + Debug + 'static,
{
    fn create_handle<M: Message>(exchange: Option<OutgoingExchange>) -> Self::Handle {
        ResponseStream::new(
            exchange.expect("a message with a response has an id"),
            StreamCodec::new::<C>(
                M::RESPONSE_START_LAYOUT,
                M::RESPONSE_END_LAYOUT,
                M::RESPONSE_ITEM_LAYOUT,
                M::FAILURE_LAYOUT,
            ),
        )
    }

    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder {
        StreamResponder::new(
            exchange,
            StreamCodec::new::<C>(
                M::RESPONSE_START_LAYOUT,
                M::RESPONSE_END_LAYOUT,
                M::RESPONSE_ITEM_LAYOUT,
                M::FAILURE_LAYOUT,
            ),
        )
    }
}
