use duplex_transport::Error;
use typecast_core::{Codec, Decode, Encode, StringLayout};

use crate::codec::PayloadCodec;

/// Handshake values use the same layouts and codec error mapping as message values.
pub struct Payload;

impl Payload {
    pub fn encode<C: Codec, T: Encode<C>>(
        value: &T,
        layout: &'static StringLayout,
    ) -> Result<Vec<u8>, Error> {
        C::encode_to_bytes(value, layout)
    }

    pub fn decode<C: Codec, T: Decode<C>>(
        bytes: &[u8],
        layout: &'static StringLayout,
    ) -> Result<T, Error> {
        C::decode_handshake(bytes, layout)
    }
}
