use duplex_transport::Error;
use typecast_binary::BinaryWriter;
use typecast_core::{Codec, StringLayout, ValidatedDecode, ValidatedEncode};
use typedef_core::{Validation, ValidationError};

use super::{CodecPayload, PayloadCodec};

type DecodeValue<T> = fn(&[u8], u16, bool, &Validation, &'static StringLayout) -> Result<T, Error>;

pub(crate) struct ValueCodec<T> {
    pub(super) layout: &'static StringLayout,
    pub(super) validate: fn(&T, &Validation) -> Result<(), ValidationError>,
    pub(super) encode_into: fn(&T, &mut BinaryWriter, &'static StringLayout) -> Result<(), Error>,
    pub(super) encode_to_bytes: fn(&T, &'static StringLayout) -> Result<Vec<u8>, Error>,
    decode: DecodeValue<T>,
}

impl<T> Clone for ValueCodec<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ValueCodec<T> {}

impl<T> ValueCodec<T> {
    pub(crate) fn new<C: Codec>(layout: &'static StringLayout) -> Self
    where
        T: ValidatedDecode<C> + ValidatedEncode<C>,
    {
        Self {
            layout,
            validate: T::validate,
            encode_into: C::encode_into::<T>,
            encode_to_bytes: C::encode_to_bytes::<T>,
            decode: C::decode_with_validation::<T>,
        }
    }

    pub(crate) fn decode(
        self,
        body: &[u8],
        minor: u16,
        validates: bool,
        validation: &Validation,
    ) -> Result<T, Error> {
        (self.decode)(body, minor, validates, validation, self.layout)
    }

    pub(crate) fn encode_payload<'a>(&'a self, value: &'a T) -> CodecPayload<'a, T> {
        CodecPayload::new(value, self)
    }
}
