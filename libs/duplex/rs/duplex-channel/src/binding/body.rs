use duplex_transport::Error;
use typecast_core::{BorrowDecode, Codec};

use super::{InboundMessage, InboundNotification};
use crate::codec::{Body, PayloadCodec};

pub(crate) struct BodyReader<'a>(&'a Body);

impl<'a> BodyReader<'a> {
    pub(crate) fn new(body: &'a Body) -> Self {
        Self(body)
    }

    pub(crate) fn decode_ref<C: Codec, N: InboundNotification<C>>(
        &self,
    ) -> Result<N::Ref<'a>, Error> {
        N::decode_ref(
            self.0.bytes(),
            self.0.minor(),
            self.0.validates(),
            self.0.validation(),
        )
    }

    pub(crate) fn decode_message<C: Codec, M: InboundMessage<C>>(&self) -> Result<M, Error> {
        M::decode_body(
            self.0.bytes(),
            self.0.minor(),
            self.0.validates(),
            self.0.validation(),
        )
    }

    pub(crate) fn decode_request_ref<C: Codec, T: BorrowDecode<'a, C>>(&self) -> Result<T, Error> {
        C::decode_ref_with_validation(
            self.0.bytes(),
            self.0.minor(),
            self.0.validates(),
            self.0.validation(),
        )
    }
}
