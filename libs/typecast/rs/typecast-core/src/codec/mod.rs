pub(crate) mod error;

use typedef_core::{Validatable, Validation};

use crate::CodecError;

pub const NEWEST_MINOR: u16 = u16::MAX;

pub trait Codec: Sized + 'static {
    type Writer;
    type Reader<'de>;
    type Error: CodecError;

    fn create_writer(bytes: Vec<u8>, minor: u16) -> Self::Writer;

    fn into_bytes(writer: Self::Writer) -> Vec<u8>;

    fn create_reader(bytes: &[u8], minor: u16, validates: bool) -> Self::Reader<'_>;

    fn verify_end(reader: &Self::Reader<'_>) -> Result<(), Self::Error>;

    fn to_bytes<T: Encode<Self> + ?Sized>(value: &T) -> Result<Vec<u8>, Self::Error> {
        let mut writer = Self::create_writer(Vec::new(), NEWEST_MINOR);

        value.encode(&mut writer)?;

        Ok(Self::into_bytes(writer))
    }

    fn from_bytes<T: Decode<Self>>(bytes: &[u8]) -> Result<T, Self::Error> {
        let mut reader = Self::create_reader(bytes, NEWEST_MINOR, false);
        let value = T::decode(&mut reader)?;

        Self::verify_end(&reader)?;

        Ok(value)
    }
}

pub trait Encode<C: Codec> {
    /// Fails for a value the writer's minor doesn't declare, such as a newer variant.
    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error>;
}

pub trait Decode<C: Codec>: Sized {
    fn decode(reader: &mut C::Reader<'_>) -> Result<Self, C::Error>;
}

pub trait BorrowDecode<'de, C: Codec>: Sized {
    fn decode_ref(reader: &mut C::Reader<'de>) -> Result<Self, C::Error>;

    /// Checks `validation` only when the reader validates.
    fn decode_ref_with_validation(
        reader: &mut C::Reader<'de>,
        validation: &Validation,
    ) -> Result<Self, C::Error>;
}

pub trait ValidatedEncode<C: Codec>: Encode<C> + Validatable {}

impl<C: Codec, T: Encode<C> + Validatable + ?Sized> ValidatedEncode<C> for T {}

pub trait ValidatedDecode<C: Codec>: Decode<C> {
    /// Checks `validation` only when the reader validates.
    fn decode_with_validation(
        reader: &mut C::Reader<'_>,
        validation: &Validation,
    ) -> Result<Self, C::Error>;
}

impl<C: Codec, T: Encode<C> + ?Sized> Encode<C> for &T {
    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error> {
        (**self).encode(writer)
    }
}

impl<C: Codec, T: Encode<C> + ?Sized> Encode<C> for Box<T> {
    fn encode(&self, writer: &mut C::Writer) -> Result<(), C::Error> {
        (**self).encode(writer)
    }
}
