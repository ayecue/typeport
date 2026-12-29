use duplex_core::definition::ErrorCode;
use duplex_core::{ExchangeShape, Message};
use typecast_core::{Codec, ValidatedDecode, ValidatedEncode};

use super::{ExchangeCodec, TypeMarker};
use crate::binding::Exchange;
use crate::codec::ValueCodec;
use crate::exchange::{IncomingExchange, IncomingStream, OutgoingExchange, StreamWriter};

#[doc(hidden)]
pub struct StreamExchange<E, I, X>(TypeMarker<(E, I, X)>);

impl<E: 'static, I: 'static, X: ExchangeShape> ExchangeShape for StreamExchange<E, I, X> {
    const HAS_MESSAGE_STREAM: bool = true;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = X::HAS_RESPONSE_STREAM;
}

impl<E: 'static, I: 'static, X: Exchange> Exchange for StreamExchange<E, I, X> {
    type Handle = (StreamWriter<E, I>, X::Handle);
    type Responder = (IncomingStream<E, I>, X::Responder);

    const RESPONDER_REFS: u8 = 1 + X::RESPONDER_REFS;
    const SENT_REFS: u8 = 1 + X::SENT_REFS;

    fn reject((_, responder): Self::Responder, code: ErrorCode) {
        X::reject(responder, code);
    }
}

impl<E, I, X, C: Codec> ExchangeCodec<C> for StreamExchange<E, I, X>
where
    E: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    I: ValidatedEncode<C> + ValidatedDecode<C> + 'static,
    X: ExchangeCodec<C>,
{
    fn create_handle<M: Message>(exchange: Option<OutgoingExchange>) -> Self::Handle {
        let exchange = exchange.expect("a message with a stream has an id");
        let writer = StreamWriter::new(
            &exchange,
            ValueCodec::new::<C>(M::MESSAGE_END_LAYOUT),
            ValueCodec::new::<C>(M::MESSAGE_ITEM_LAYOUT),
        );

        (writer, X::create_handle::<M>(Some(exchange)))
    }

    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder {
        (
            IncomingStream::new(
                exchange,
                ValueCodec::new::<C>(M::MESSAGE_END_LAYOUT),
                ValueCodec::new::<C>(M::MESSAGE_ITEM_LAYOUT),
            ),
            X::create_responder::<M>(exchange),
        )
    }
}
