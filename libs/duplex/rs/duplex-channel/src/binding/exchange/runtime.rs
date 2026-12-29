use duplex_core::{ErrorCode, ExchangeShape, Message, NoResponse};
use typecast_core::Codec;

use crate::exchange::{IncomingExchange, OutgoingExchange};

pub type ResponderOf<M> = <<M as Message>::Exchange as Exchange>::Responder;

pub trait Exchange: ExchangeShape {
    type Handle;
    type Responder;
    const SENT_REFS: u8;
    const RESPONDER_REFS: u8;

    fn reject(responder: Self::Responder, code: ErrorCode);
}

impl Exchange for NoResponse {
    type Handle = ();
    type Responder = ();

    const RESPONDER_REFS: u8 = 0;
    const SENT_REFS: u8 = 0;

    fn reject((): (), _: ErrorCode) {}
}

pub(in crate::binding) type TypeMarker<T> = std::marker::PhantomData<fn() -> T>;

#[doc(hidden)]
pub trait ExchangeCodec<C: Codec>: Exchange {
    fn create_handle<M: Message>(exchange: Option<OutgoingExchange>) -> Self::Handle;
    fn create_responder<M: Message>(exchange: &IncomingExchange) -> Self::Responder;
}

impl<C: Codec> ExchangeCodec<C> for NoResponse {
    fn create_handle<M: Message>(_: Option<OutgoingExchange>) {}

    fn create_responder<M: Message>(_: &IncomingExchange) {}
}
