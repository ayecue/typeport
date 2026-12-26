use std::marker::PhantomData;

use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typecast_core::Codec;
use typedef_core::{Validation, ValidationError};

use super::OutboundMessage;
use crate::codec::Payload;

pub(crate) struct MessagePayload<'a, M, C> {
    message: &'a M,
    codec: PhantomData<fn() -> C>,
}

impl<'a, M, C> MessagePayload<'a, M, C> {
    pub(crate) fn new(message: &'a M) -> Self {
        Self {
            message,
            codec: PhantomData,
        }
    }
}

impl<C: Codec, M: OutboundMessage<C>> Payload for MessagePayload<'_, M, C> {
    fn validate(&self, validation: &Validation) -> Result<(), ValidationError> {
        self.message.validate(validation)
    }

    fn encode_into(&self, frames: &mut BinaryWriter) -> Result<(), Error> {
        self.message.encode_into(frames)
    }

    fn encode_to_bytes(&self) -> Result<Vec<u8>, Error> {
        self.message.encode_body()
    }
}
