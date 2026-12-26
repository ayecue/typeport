use duplex_core::Message;
use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typecast_core::{Codec, Decode, StringLayout, ValidatedEncode};
use typedef_core::Validatable;

use crate::binding::{Exchange, ExchangeCodec};
use crate::codec::PayloadCodec;
use crate::exchange::OutgoingExchange;

type HandleOf<M> = <<M as Message>::Exchange as Exchange>::Handle;

#[doc(hidden)]
pub trait OutboundMessage<C: Codec>: Message<Exchange: Exchange> + Validatable {
    /// Encodes at the minor of `frames`.
    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error>;

    fn encode_body(&self) -> Result<Vec<u8>, Error>;

    fn transcode(body: &[u8], frames: &mut BinaryWriter) -> Result<(), Error>;

    fn create_handle(exchange: Option<OutgoingExchange>) -> HandleOf<Self>;
}

impl<C: Codec, M> OutboundMessage<C> for M
where
    M: Message + ValidatedEncode<C> + Decode<C>,
    M::Exchange: ExchangeCodec<C>,
{
    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        C::encode_into(self, frames, &StringLayout::Utf8)
    }

    fn encode_body(&self) -> Result<Vec<u8>, Error> {
        C::encode_to_bytes(self, &StringLayout::Utf8)
    }

    fn transcode(body: &[u8], frames: &mut BinaryWriter) -> Result<(), Error> {
        C::transcode::<M>(body, frames)
    }

    fn create_handle(exchange: Option<OutgoingExchange>) -> HandleOf<Self> {
        <M::Exchange as ExchangeCodec<C>>::create_handle::<M>(exchange)
    }
}
