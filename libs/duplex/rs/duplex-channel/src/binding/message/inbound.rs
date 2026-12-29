use duplex_core::Message;
use duplex_transport::Error;
use typecast_core::{Codec, StringLayout, ValidatedDecode};
use typedef_core::Validation;

use crate::binding::{ExchangeCodec, ResponderOf};
use crate::codec::PayloadCodec;
use crate::exchange::IncomingExchange;

#[doc(hidden)]
pub trait InboundMessage<C: Codec>: Message<Exchange: crate::binding::Exchange> + Sized {
    fn decode_body(
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self, Error>;

    fn create_responder(exchange: &IncomingExchange) -> ResponderOf<Self>;
}

impl<C: Codec, M> InboundMessage<C> for M
where
    M: Message + ValidatedDecode<C>,
    M::Exchange: ExchangeCodec<C>,
{
    fn decode_body(
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<Self, Error> {
        C::decode_with_validation(body, minor, validates, validation, &StringLayout::Utf8)
    }

    fn create_responder(exchange: &IncomingExchange) -> ResponderOf<Self> {
        <M::Exchange as ExchangeCodec<C>>::create_responder::<M>(exchange)
    }
}
