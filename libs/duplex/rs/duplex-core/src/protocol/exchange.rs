use std::fmt::Debug;

use typecast_core::{Codec, ValidatedDecode, ValidatedEncode};

use super::Message;
use crate::channel::{
    IncomingExchange, IncomingStream, OutgoingExchange, PendingResponse, Responder, ResponseStream,
    StreamResponder, StreamWriter,
};
use crate::codec::{StreamCodec, ValueCodec};
use crate::definition::ErrorCode;

type TypeMarker<T> = std::marker::PhantomData<fn() -> T>;

#[doc(hidden)]
pub trait Exchange: 'static {
    type Handle;
    type Responder;
    const HAS_RESPONSE: bool;
    const HAS_MESSAGE_STREAM: bool;
    const HAS_RESPONSE_STREAM: bool;
    const SENT_REFS: u8;
    const RESPONDER_REFS: u8;

    fn reject(responder: Self::Responder, code: ErrorCode);
}

#[doc(hidden)]
pub trait ExchangeCodec<C: Codec>: Exchange {
    fn create_handle<M: Message>(exchange: Option<OutgoingExchange>) -> Self::Handle;
    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder;
}

#[doc(hidden)]
pub struct NoResponse;

#[doc(hidden)]
pub struct ValueResponse<R, F = std::convert::Infallible>(TypeMarker<(R, F)>);

#[doc(hidden)]
pub struct StreamResponse<S, E, I, F = std::convert::Infallible>(TypeMarker<(S, E, I, F)>);

#[doc(hidden)]
pub struct StreamExchange<E, I, X>(TypeMarker<(E, I, X)>);

impl Exchange for NoResponse {
    type Handle = ();
    type Responder = ();

    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = false;
    const HAS_RESPONSE_STREAM: bool = false;
    const RESPONDER_REFS: u8 = 0;
    const SENT_REFS: u8 = 0;

    fn reject((): (), _: ErrorCode) {}
}

impl<C: Codec> ExchangeCodec<C> for NoResponse {
    fn create_handle<M: Message>(_: Option<OutgoingExchange>) {}

    fn create_responder<M: Message>(_: &IncomingExchange) {}
}

impl<R: 'static, F: Debug + 'static> Exchange for ValueResponse<R, F> {
    type Handle = PendingResponse<R, F>;
    type Responder = Responder<R, F>;

    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = false;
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

impl<S: 'static, E: 'static, I: 'static, F: Debug + 'static> Exchange
    for StreamResponse<S, E, I, F>
{
    type Handle = ResponseStream<S, E, I, F>;
    type Responder = StreamResponder<S, E, I, F>;

    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = true;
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
            StreamCodec::new::<C, M>(),
        )
    }

    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder {
        StreamResponder::new(exchange, StreamCodec::new::<C, M>())
    }
}

impl<E: 'static, I: 'static, X: Exchange> Exchange for StreamExchange<E, I, X> {
    type Handle = (StreamWriter<E, I>, X::Handle);
    type Responder = (IncomingStream<E, I>, X::Responder);

    const HAS_MESSAGE_STREAM: bool = true;
    const HAS_RESPONSE: bool = true;
    const HAS_RESPONSE_STREAM: bool = X::HAS_RESPONSE_STREAM;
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
