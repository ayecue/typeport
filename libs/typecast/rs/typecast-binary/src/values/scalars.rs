use std::convert::Infallible;

use typecast_core::{Append, Decode, Encode};

use crate::error::{DecodeFailure, Error};
use crate::{Binary, BinaryReader, BinaryWriter};

macro_rules! impl_scalar_codec {
    ($($ty:ty => $write:ident, $read:ident $(, $write_items:ident, $read_items:ident $(($convert:path))?)?);* $(;)?) => {
        $(
            impl Encode<Binary> for $ty {
                fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
                    BinaryWriter::start_append(output).$write(*self);
                    Ok(())
                }

                fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
                    writer.$write(*self);
                    Ok(())
                }

                $(
                    fn encode_items(items: &[Self], writer: &mut BinaryWriter) -> Result<(), Error> {
                        writer.output().$write_items(items);
                        Ok(())
                    }

                    fn encode_append_items(items: &[Self], output: Append<'_>) -> Result<(), Error> {
                        BinaryWriter::start_append(output).$write_items(items);
                        Ok(())
                    }
                )?
            }

            impl Decode<Binary> for $ty {
                fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
                    reader.$read()
                }

                $(
                    fn decode_items(reader: &mut BinaryReader<'_>, length: usize, _: usize) -> Result<Vec<Self>, Error> {
                        reader.$read_items(length $(, $convert)?)
                    }
                )?
            }
        )*
    };
}

impl Encode<Binary> for bool {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_bool(*self);

        Ok(())
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_bool(*self);

        Ok(())
    }

    fn encode_items(items: &[Self], writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.output().write_bool_bits(items);

        Ok(())
    }

    fn encode_append_items(items: &[Self], output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_bool_bits(items);

        Ok(())
    }

    fn encode_option_items(
        items: &[Option<Self>],
        writer: &mut BinaryWriter,
    ) -> Result<bool, Error> {
        writer.output().write_nullable_bool_bits(items);

        Ok(true)
    }

    fn encode_append_option_items(
        items: &[Option<Self>],
        output: Append<'_>,
    ) -> Result<bool, Error> {
        BinaryWriter::start_append(output).write_nullable_bool_bits(items);

        Ok(true)
    }
}

impl Decode<Binary> for bool {
    fn decode(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        reader.read_bool()
    }

    fn decode_items(
        reader: &mut BinaryReader<'_>,
        length: usize,
        _: usize,
    ) -> Result<Vec<Self>, Error> {
        reader.read_bool_bits(length)
    }

    fn decode_option_items(
        reader: &mut BinaryReader<'_>,
        length: usize,
        _: usize,
    ) -> Result<Option<Vec<Option<Self>>>, Error> {
        reader.read_nullable_bool_bits(length).map(Some)
    }
}

impl_scalar_codec! {
    char => write_char, read_char;
    u8 => write_u8, read_u8, write_raw, read_fixed_items(u8::from_le_bytes);
    u16 => write_u16, read_u16;
    u32 => write_u32, read_u32;
    u64 => write_u64, read_u64;
    i8 => write_i8, read_i8, write_i8_slice, read_fixed_items(i8::from_le_bytes);
    i16 => write_i16, read_i16;
    i32 => write_i32, read_i32;
    i64 => write_i64, read_i64;
    f32 => write_f32, read_f32, write_f32_slice, read_fixed_items(f32::from_le_bytes);
    f64 => write_f64, read_f64, write_f64_slice, read_fixed_items(f64::from_le_bytes);
}

impl Encode<Binary> for str {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        BinaryWriter::start_append(output).write_string(self)
    }

    fn encode(&self, writer: &mut BinaryWriter) -> Result<(), Error> {
        writer.write_string(self)
    }
}

impl Encode<Binary> for String {
    fn encode_append(&self, output: Append<'_>) -> Result<(), Error> {
        self.as_str().encode_append(output)
    }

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
    fn encode_append(&self, _: Append<'_>) -> Result<(), Error> {
        Ok(())
    }

    fn encode(&self, _writer: &mut BinaryWriter) -> Result<(), Error> {
        Ok(())
    }
}

impl Decode<Binary> for () {
    fn decode(_reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Ok(())
    }
}
