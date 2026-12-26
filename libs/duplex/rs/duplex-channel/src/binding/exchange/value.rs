use std::fmt::Debug;

use duplex_core::definition::ErrorCode;
use duplex_core::{ExchangeShape, Message};
use typecast_core::{Codec, ValidatedDecode, ValidatedEncode};

use super::{ExchangeCodec, TypeMarker};
use crate::binding::Exchange;
use crate::codec::ValueCodec;
use crate::exchange::{IncomingExchange, OutgoingExchange, PendingResponse, Responder};

#[doc(hidden)]
pub struct ValueResponse<R, F = std::convert::Infallible>(TypeMarker<(R, F)>);

impl<R: 'static, F: 'static> ExchangeShape for ValueResponse<R, F> {
    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = false;
}

impl<R: 'static, F: Debug + 'static> Exchange for ValueResponse<R, F> {
    type Handle = PendingResponse<R, F>;
    type Responder = Responder<R, F>;

    const RESPONDER_REFS: u8 = 1;
    const SENT_REFS: u8 = 1;

    fn reject(responder: Self::Responder, code: ErrorCode) {
        responder.reject(code);
    }
}

impl<R, F, C: Codec> ExchangeCodec<C> for ValueResponse<R, F>
where
    R: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    F: ValidatedEncode<C> + ValidatedDecode<C> + Debug + 'static,
{
    fn create_handle<M: Message>(exchange: Option<OutgoingExchange>) -> Self::Handle {
        PendingResponse::new(
            exchange.expect("a message with a response has an id"),
            ValueCodec::new::<C>(M::RESPONSE_END_LAYOUT),
            ValueCodec::new::<C>(M::FAILURE_LAYOUT),
        )
    }

    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder {
        Responder::new(
            exchange,
            ValueCodec::new::<C>(M::RESPONSE_END_LAYOUT),
            ValueCodec::new::<C>(M::FAILURE_LAYOUT),
        )
    }
}
