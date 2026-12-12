use std::convert::Infallible;

use typecast_core::{Decode, Encode};

use crate::error::{DecodeFailure, Error};
use crate::{Binary, BinaryReader, BinaryWriter};

macro_rules! impl_scalar_codec {
    ($($ty:ty => $write:ident, $read:ident);* $(;)?) => {
        $(
            impl Encode<Binary> for $ty {
                fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
                    writer.$write(*self);
                    Ok(())
                }
            }

            impl Decode<Binary> for $ty {
                fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
                    reader.$read()
                }
            }
        )*
    };
}

impl_scalar_codec! {
    bool => write_bool, read_bool;
    char => write_char, read_char;
    u8 => write_u8, read_u8;
    u16 => write_u16, read_u16;
    u32 => write_u32, read_u32;
    u64 => write_u64, read_u64;
    i8 => write_i8, read_i8;
    i16 => write_i16, read_i16;
    i32 => write_i32, read_i32;
    i64 => write_i64, read_i64;
    f32 => write_f32, read_f32;
    f64 => write_f64, read_f64;
}

impl Encode<Binary> for str {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_string(self)
    }
}

impl Encode<Binary> for String {
    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_string(self)
    }
}

impl Decode<Binary> for String {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_string()
    }
}

impl Encode<Binary> for Infallible {
    fn encode(&self, _writer: &mut BinaryWriter) -> Result<(), Error> {
        match *self {}
    }
}

impl Decode<Binary> for Infallible {
    fn decode(_reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Err(Error::Decode(DecodeFailure::Uninhabited))
    }
}

impl Encode<Binary> for () {
    fn encode(&self, _writer: &mut BinaryWriter) -> Result<(), Error> {
        Ok(())
    }
}

impl Decode<Binary> for () {
    fn decode(_reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Ok(())
    }
}
