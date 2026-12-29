use duplex_channel::endpoint::Payload;
use duplex_core::Protocol;
use duplex_transport::Error;
use typecast_core::{Codec, Decode, Encode};

pub trait ClientCodec<C: Codec>: Protocol {
    fn encode_open(value: &Self::Open) -> Result<Vec<u8>, Error>;
    fn decode_ack(value: &[u8]) -> Result<Self::Ack, Error>;
    fn decode_refusal(value: &[u8]) -> Result<Self::Refusal, Error>;
}

impl<Pr: Protocol, C: Codec> ClientCodec<C> for Pr
where
    Pr::Open: Encode<C>,
    Pr::Ack: Decode<C>,
    Pr::Refusal: Decode<C>,
{
    fn encode_open(value: &Self::Open) -> Result<Vec<u8>, Error> {
        Payload::encode::<C, _>(value, Self::OPEN_LAYOUT)
    }

    fn decode_ack(value: &[u8]) -> Result<Self::Ack, Error> {
        Payload::decode::<C, _>(value, Self::ACK_LAYOUT)
    }

    fn decode_refusal(value: &[u8]) -> Result<Self::Refusal, Error> {
        Payload::decode::<C, _>(value, Self::REFUSAL_LAYOUT)
    }
}

pub(crate) struct HandshakeCodec<Pr: Protocol> {
    pub(crate) decode_ack: fn(&[u8]) -> Result<Pr::Ack, Error>,
    pub(crate) decode_refusal: fn(&[u8]) -> Result<Pr::Refusal, Error>,
}

impl<Pr: Protocol> HandshakeCodec<Pr> {
    pub(crate) fn new<C: Codec>() -> Self
    where
        Pr: ClientCodec<C>,
    {
        Self {
            decode_ack: <Pr as ClientCodec<C>>::decode_ack,
            decode_refusal: <Pr as ClientCodec<C>>::decode_refusal,
        }
    }
}
