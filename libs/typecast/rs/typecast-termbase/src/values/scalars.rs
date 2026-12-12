use typecast_core::{Decode, Encode};

use crate::{Error, Termbase, TermbaseReader, TermbaseWriter};

macro_rules! impl_integer_codec {
    ($($ty:ty),*) => {
        $(
            impl Encode<Termbase> for $ty {
                fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
                    writer.write_integer(*self);
                    Ok(())
                }
            }

            impl Decode<Termbase> for $ty {
                fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
                    let value = reader.read_integer(i128::from(<$ty>::MIN), i128::from(<$ty>::MAX))?;

                    Ok(<$ty>::try_from(value).expect("read_integer checks the range"))
                }
            }
        )*
    };
}

impl_integer_codec!(u8, u16, u32, u64, i8, i16, i32, i64);

impl Encode<Termbase> for f64 {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        writer.write_float(*self)
    }
}

impl Decode<Termbase> for f64 {
    fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
        reader.read_float()
    }
}

impl Encode<Termbase> for bool {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        writer.write_integer(u8::from(*self));

        Ok(())
    }
}

impl Decode<Termbase> for bool {
    fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
        Ok(reader.read_integer(0, 1)? == 1)
    }
}

impl Encode<Termbase> for str {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        writer.write_string(self)
    }
}

impl Encode<Termbase> for String {
    fn encode(&self, writer: &mut TermbaseWriter) -> Result<(), Error> {
        writer.write_string(self)
    }
}

impl Decode<Termbase> for String {
    fn decode(reader: &mut TermbaseReader<'_>) -> Result<Self, Error> {
        reader.read_string()
    }
}
