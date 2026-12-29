use duplex_channel::endpoint::Payload;
use duplex_core::Protocol;
use duplex_transport::Error;
use typecast_core::{Codec, Decode, Encode};

pub trait ProviderCodec<C: Codec>: crate::ProviderProtocol {
    fn decode_open(value: &[u8]) -> Result<Self::Open, Error>;
    fn encode_ack(value: &Self::Ack) -> Result<Vec<u8>, Error>;
    fn encode_refusal(value: &Self::Refusal) -> Result<Vec<u8>, Error>;
}

impl<Pr: crate::ProviderProtocol, C: Codec> ProviderCodec<C> for Pr
where
    Pr::Open: Decode<C>,
    Pr::Ack: Encode<C>,
    Pr::Refusal: Encode<C>,
{
    fn decode_open(value: &[u8]) -> Result<Self::Open, Error> {
        Payload::decode::<C, _>(value, Self::OPEN_LAYOUT)
    }

    fn encode_ack(value: &Self::Ack) -> Result<Vec<u8>, Error> {
        Payload::encode::<C, _>(value, Self::ACK_LAYOUT)
    }

    fn encode_refusal(value: &Self::Refusal) -> Result<Vec<u8>, Error> {
        Payload::encode::<C, _>(value, Self::REFUSAL_LAYOUT)
    }
}

pub(crate) struct HandshakeCodec<Pr: Protocol> {
    pub(crate) decode_open: fn(&[u8]) -> Result<Pr::Open, Error>,
    pub(crate) encode_ack: fn(&Pr::Ack) -> Result<Vec<u8>, Error>,
    pub(crate) encode_refusal: fn(&Pr::Refusal) -> Result<Vec<u8>, Error>,
}

impl<Pr: Protocol> HandshakeCodec<Pr> {
    pub(crate) fn new<C: Codec>() -> Self
    where
        Pr: ProviderCodec<C>,
    {
        Self {
            decode_open: <Pr as ProviderCodec<C>>::decode_open,
            encode_ack: <Pr as ProviderCodec<C>>::encode_ack,
            encode_refusal: <Pr as ProviderCodec<C>>::encode_refusal,
        }
    }
}
