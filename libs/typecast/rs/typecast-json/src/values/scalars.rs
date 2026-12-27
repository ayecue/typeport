use std::borrow::Cow;
use std::convert::Infallible;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use typecast_core::{Decode, Encode};
use typedef_core::{Bytes, Fixed32, Fixed64};

use crate::error::{DecodeFailure, EncodeFailure};
use crate::{Error, Json, JsonReader, JsonWriter};

impl JsonReader<'_> {
    fn parse_integer<T: FromStr + TryFrom<u64>>(&self, text: &str) -> Result<T, Error> {
        const MAX_EXACT_DIGITS: usize = 19;

        if !text.is_empty()
            && text.len() <= MAX_EXACT_DIGITS
            && let Some(value) = text.bytes().try_fold(0_u64, |value, byte| {
                byte.is_ascii_digit()
                    .then(|| value * 10 + u64::from(byte - b'0'))
            })
        {
            return T::try_from(value).map_err(|_| self.fail(DecodeFailure::NumberRange));
        }

        if text.contains(['.', 'e', 'E']) {
            return Err(self.fail(DecodeFailure::TypeMismatch {
                target: "an integer",
                actual: "a fraction",
            }));
        }

        text.parse()
            .map_err(|_| self.fail(DecodeFailure::NumberRange))
    }
}

impl JsonReader<'_> {
    /// Accepts integral values written as fractions or exponents, matching `JSON.parse`.
    fn parse_integral_number<T: FromStr + TryFrom<u64>>(&self, text: &str) -> Result<T, Error> {
        if !text.bytes().any(|byte| matches!(byte, b'.' | b'e' | b'E')) {
            return self.parse_integer(text);
        }

        let value: f64 = text
            .parse()
            .map_err(|_| self.fail(DecodeFailure::NumberRange))?;

        if !value.is_finite() {
            return Err(self.fail(DecodeFailure::NumberRange));
        }

        if value.fract() != 0.0 {
            return Err(self.fail(DecodeFailure::TypeMismatch {
                target: "an integer",
                actual: "a fraction",
            }));
        }

        self.parse_integer(&format!("{value:.0}"))
    }
}

macro_rules! number {
    ($($ty:ty),*) => {
        $(
            impl Encode<Json> for $ty {
                fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
                    writer.write_i64(i64::from(*self));

                    Ok(())
                }
            }

            impl Decode<Json> for $ty {
                fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
                    if let Some(value) = reader.read_small_integer()? {
                        return Self::try_from(value)
                            .map_err(|_| reader.fail(DecodeFailure::NumberRange));
                    }

                    let text = reader.read_number()?;

                    reader.parse_integral_number(text)
                }
            }
        )*
    };
}

number!(u8, u16, u32, i8, i16, i32);

/// 64-bit integers are strings because most JSON readers are exact only up to 2^53.
macro_rules! wide_number {
    ($($ty:ty),*) => {
        $(
            impl Encode<Json> for $ty {
                fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
                    writer.write_quoted_ascii(itoa::Buffer::new().format(*self).as_bytes());

                    Ok(())
                }
            }

            impl Decode<Json> for $ty {
                fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
                    let text = reader.read_str()?;

                    reader.parse_integer(&text)
                }
            }
        )*
    };
}

wide_number!(u64, i64);

impl Encode<Json> for Fixed32 {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        self.0.encode(writer)
    }
}

impl Decode<Json> for Fixed32 {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        u32::decode(reader).map(Self)
    }
}

impl Encode<Json> for Fixed64 {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        self.0.encode(writer)
    }
}

impl Decode<Json> for Fixed64 {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        u64::decode(reader).map(Self)
    }
}

impl Encode<Json> for f64 {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_f64(*self)
    }
}

impl Decode<Json> for f64 {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let text = reader.read_number()?;

        text.parse::<Self>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| reader.fail(DecodeFailure::NumberRange))
    }
}

impl Encode<Json> for f32 {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_f32(*self)
    }
}

impl Decode<Json> for f32 {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let text = reader.read_number()?;
        let value: f32 = text
            .parse()
            .map_err(|_| reader.fail(DecodeFailure::NumberRange))?;

        if value.is_finite() {
            Ok(value)
        } else {
            Err(reader.fail(DecodeFailure::NumberRange))
        }
    }
}

impl Encode<Json> for bool {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_bool(*self);

        Ok(())
    }
}

impl Decode<Json> for bool {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        reader.read_bool()
    }
}

impl Encode<Json> for char {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_string(self.encode_utf8(&mut [0; 4]));

        Ok(())
    }
}

impl Decode<Json> for char {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let text = reader.read_str()?;
        let mut characters = text.chars();

        match (characters.next(), characters.next()) {
            (Some(character), None) => Ok(character),
            _ => Err(reader.fail(DecodeFailure::TypeMismatch {
                target: "one character",
                actual: "a string of another length",
            })),
        }
    }
}

impl Encode<Json> for str {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_string(self);

        Ok(())
    }
}

impl Encode<Json> for String {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        self.as_str().encode(writer)
    }
}

impl Decode<Json> for String {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        reader.read_str().map(Cow::into_owned)
    }
}

impl Encode<Json> for Bytes {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_base64(&self.0);

        Ok(())
    }
}

impl Decode<Json> for Bytes {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        let text = reader.read_str()?;

        STANDARD
            .decode(text.as_bytes())
            .map(Self)
            .map_err(|_| reader.fail(DecodeFailure::Base64))
    }
}

impl Encode<Json> for () {
    fn encode(&self, writer: &mut JsonWriter) -> Result<(), Error> {
        writer.write_null();

        Ok(())
    }
}

impl Decode<Json> for () {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        reader.read_null()
    }
}

impl Encode<Json> for Infallible {
    fn encode(&self, _: &mut JsonWriter) -> Result<(), Error> {
        Err(Error::Encode(EncodeFailure::Uninhabited))
    }
}

impl Decode<Json> for Infallible {
    fn decode(reader: &mut JsonReader<'_>) -> Result<Self, Error> {
        Err(reader.fail(DecodeFailure::Uninhabited))
    }
}
