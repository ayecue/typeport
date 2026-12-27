use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typedef_core::{Validation, ValidationError};

use super::Payload;
use crate::codec::ValueCodec;

pub(crate) struct CodecPayload<'a, T> {
    value: &'a T,
    codec: &'a ValueCodec<T>,
}

impl<'a, T> CodecPayload<'a, T> {
    pub(crate) fn new(value: &'a T, codec: &'a ValueCodec<T>) -> Self {
        Self { value, codec }
    }
}

impl<T> Payload for CodecPayload<'_, T> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        (self.codec.validate)(self.value, validation)
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        (self.codec.encode_into)(self.value, frames, self.codec.layout)
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        (self.codec.encode_to_bytes)(self.value, self.codec.layout)
    }
}
