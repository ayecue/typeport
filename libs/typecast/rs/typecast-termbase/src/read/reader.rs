use std::fmt::{Display, Write as _};

use typecast_core::NEWEST_MINOR;

use crate::{DecodeFailure, Error, Escape, EscapeFailure, FieldFailure, Unit};

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct TermbaseReader<'a> {
    values: &'a str,
    value_position: usize,
    has_values: bool,
    buffer: &'a str,
    buffer_position: usize,
    minor: u16,
    path: Vec<PathSegment>,
    failure: Option<DecodeFailure>,
}

#[derive(Debug, Clone, Copy)]
enum PathSegment {
    Field(&'static str),
    Item(usize),
}

impl<'a> TermbaseReader<'a> {
    #[must_use]
    pub fn new(values: &'a str, buffer: &'a str) -> Self {
        Self {
            values,
            value_position: 0,
            has_values: !values.is_empty(),
            buffer,
            buffer_position: 0,
            minor: NEWEST_MINOR,
            path: Vec::new(),
            failure: None,
        }
    }

    #[must_use]
    pub fn from_failure(failure: DecodeFailure) -> Self {
        Self {
            failure: Some(failure),
            ..Self::new("", "")
        }
    }

    #[must_use]
    pub fn with_minor(mut self, minor: u16) -> Self {
        self.minor = minor;

        self
    }

    #[must_use]
    pub fn minor(&self) -> u16 {
        self.minor
    }

    pub fn enter_field(&mut self, name: &'static str) {
        self.path.push(PathSegment::Field(name));
    }

    pub fn enter_item(&mut self, index: usize) {
        self.path.push(PathSegment::Item(index));
    }

    pub fn advance_item(&mut self, index: usize) {
        if let Some(PathSegment::Item(current)) = self.path.last_mut() {
            *current = index;
        }
    }

    pub fn exit(&mut self) {
        self.path.pop();
    }

    #[must_use]
    pub fn unread_values(&self) -> usize {
        if self.has_values {
            (self.values.len() - self.value_position).div_ceil(2)
        } else {
            0
        }
    }

    pub fn verify_end(&self) -> Result<(), Error> {
        self.verify_text()?;

        if self.has_values {
            return Err(Self::create_failure(
                "the numbers continue after the last value".to_owned(),
            ));
        }

        if self.buffer_position < self.buffer.len() {
            return Err(Self::create_failure(
                "the strings continue after the last string".to_owned(),
            ));
        }

        Ok(())
    }

    pub fn read_integer(&mut self, min: i128, max: i128) -> Result<i128, Error> {
        let token = self.take_number()?;
        let bytes = token.as_bytes();

        if !bytes.is_empty() {
            let (negative, digit_bytes) = if bytes[0] == b'-' {
                (true, &bytes[1..])
            } else {
                (false, bytes)
            };

            if !digit_bytes.is_empty() && digit_bytes.len() <= 18 {
                let mut acc = 0_u64;
                let mut all_digits = true;

                for &byte in digit_bytes {
                    let digit = byte.wrapping_sub(b'0');

                    if digit > 9 {
                        all_digits = false;
                        break;
                    }

                    acc = acc * 10 + u64::from(digit);
                }

                if all_digits {
                    let value = if negative {
                        -i128::from(acc)
                    } else {
                        i128::from(acc)
                    };

                    return if (min..=max).contains(&value) {
                        Ok(value)
                    } else {
                        Err(self.create_error(format_args!("is {token}, outside {min} to {max}")))
                    };
                }
            }
        }

        self.read_integer_slow(token, min, max)
    }

    #[cold]
    #[inline(never)]
    fn read_integer_slow(&self, token: &str, min: i128, max: i128) -> Result<i128, Error> {
        let digits = token.strip_prefix('-').unwrap_or(token);

        if Self::is_digits(digits) {
            return match token.parse::<i128>() {
                Ok(value) if (min..=max).contains(&value) => Ok(value),
                _ => Err(self.create_error(format_args!("is {token}, outside {min} to {max}"))),
            };
        }

        let is_fraction = digits.split_once('.').is_some_and(|(integer, fraction)| {
            Self::is_digits(integer) && Self::is_digits(fraction)
        });

        if is_fraction {
            Err(self.create_error(format_args!("is {token}, not an integer")))
        } else {
            Err(self.create_error(format_args!("is \"{token}\", not a number")))
        }
    }

    /// A finite number in the printed forms: an integer (`-12`), a decimal (`12.5`) or the exponent form
    /// (`1.234568E+010`, `5.000000E-07`), rounded to the nearest double.
    pub fn read_float(&mut self) -> Result<f64, Error> {
        let token = self.take_number()?;

        if !Self::is_number(token) {
            return Err(self.create_error(format_args!("is \"{token}\", not a number")));
        }

        match token.parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(value),
            _ => Err(self.create_error(format_args!("is {token}, outside the finite numbers"))),
        }
    }

    pub fn read_length(&mut self) -> Result<usize, Error> {
        let length = self.read_integer(0, i128::from(u32::MAX))?;

        Ok(usize::try_from(length).expect("a u32 fits a usize"))
    }

    pub fn read_string(&mut self) -> Result<String, Error> {
        let length = self.read_length()?;
        let text = self.take_text(length)?;

        Escape::read(text).map_err(|failure| match failure {
            EscapeFailure::Unknown(letter) => self.create_error(format_args!(
                "has the unknown escape \"{}{letter}\"",
                Escape::CHARACTER
            )),
            EscapeFailure::End => self.create_error("ends inside an escape"),
        })
    }

    pub fn read_units<T: TryFrom<u64>>(&mut self) -> Result<Vec<T>, Error> {
        let count = self.read_length()?;
        let text = self.take_text(count)?;
        let mut values = Vec::with_capacity(count);
        let mut value = 0_u64;
        let mut shift = 0;

        for character in text.chars() {
            let Some(unit) = Unit::from_char(character) else {
                return Err(self.create_error("has a character outside the termbase units"));
            };

            value |= u64::from(unit & Unit::PAYLOAD) << shift;

            if unit & Unit::CONTINUATION == 0 {
                values.push(T::try_from(value).map_err(|_| {
                    self.create_error(format_args!(
                        "has the value {value}, too large for its items"
                    ))
                })?);
                value = 0;
                shift = 0;
            } else if shift >= u64::BITS - Unit::PAYLOAD_BITS {
                return Err(self.create_error("has a unit value of more than 64 bits"));
            } else {
                shift += Unit::PAYLOAD_BITS;
            }
        }

        if shift > 0 {
            return Err(self.create_error("ends inside a unit value"));
        }

        Ok(values)
    }

    pub fn read_packed_bytes(&mut self, count: usize) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::with_capacity(count.min(self.buffer.len() * 2));
        let mut characters = self.buffer[self.buffer_position..].chars();
        let mut bits = 0_u32;
        let mut length = 0;

        while bytes.len() < count {
            if length < 8 {
                let character = characters
                    .next()
                    .ok_or(Error::Decode(DecodeFailure::InputEnd))?;
                let unit = Unit::from_char(character)
                    .ok_or(Error::Decode(DecodeFailure::InvalidCharacter))?;

                self.buffer_position += character.len_utf8();
                bits |= u32::from(unit) << length;
                length += Unit::BITS;
            }

            bytes.push(u8::try_from(bits & 0xff).expect("a byte"));
            bits >>= 8;
            length -= 8;
        }

        Ok(bytes)
    }

    pub fn create_error(&self, problem: impl Display) -> Error {
        let mut message = String::new();

        for (index, segment) in self.path.iter().enumerate() {
            let _ = match segment {
                PathSegment::Field(name) if index == 0 => write!(message, "{name}"),
                PathSegment::Field(name) => write!(message, ".{name}"),
                PathSegment::Item(item) => write!(message, "[{item}]"),
            };
        }

        if message.is_empty() {
            message.push_str("the next value");
        }

        let _ = write!(message, " {problem}");

        Self::create_failure(message)
    }

    fn take_number(&mut self) -> Result<&'a str, Error> {
        self.verify_text()?;

        if !self.has_values {
            return Err(self.create_error("is missing"));
        }

        let remainder = &self.values[self.value_position..];

        Ok(match remainder.find(',') {
            Some(end) => {
                self.value_position += end + 1;

                &remainder[..end]
            }
            None => {
                self.value_position = self.values.len();
                self.has_values = false;

                remainder
            }
        })
    }

    fn take_text(&mut self, length: usize) -> Result<&'a str, Error> {
        let start = self.buffer_position;

        if self.buffer.len() - start >= length
            && self.buffer.as_bytes()[start..start + length].is_ascii()
        {
            self.buffer_position = start + length;

            return Ok(&self.buffer[start..self.buffer_position]);
        }

        let mut units = 0;

        for character in self.buffer[start..].chars() {
            if units >= length {
                break;
            }

            units += character.len_utf16();
            self.buffer_position += character.len_utf8();
        }

        match units.cmp(&length) {
            std::cmp::Ordering::Equal => Ok(&self.buffer[start..self.buffer_position]),
            std::cmp::Ordering::Less => Err(self.create_error(format_args!(
                "is {length} characters long, past the end of the strings"
            ))),
            std::cmp::Ordering::Greater => Err(self.create_error(format_args!(
                "is {length} characters long, which splits a character"
            ))),
        }
    }

    fn verify_text(&self) -> Result<(), Error> {
        self.failure
            .clone()
            .map_or(Ok(()), |failure| Err(Error::Decode(failure)))
    }

    /// `-?digits(.digits)?(E[+-]digits)?`.
    fn is_number(text: &str) -> bool {
        let magnitude = text.strip_prefix('-').unwrap_or(text);
        let (mantissa, exponent) = match magnitude.split_once('E') {
            Some((mantissa, exponent)) => (mantissa, Some(exponent)),
            None => (magnitude, None),
        };
        let is_mantissa = match mantissa.split_once('.') {
            Some((integer, fraction)) => Self::is_digits(integer) && Self::is_digits(fraction),
            None => Self::is_digits(mantissa),
        };
        let is_exponent = exponent.is_none_or(|exponent| {
            exponent
                .strip_prefix(['+', '-'])
                .is_some_and(Self::is_digits)
        });

        is_mantissa && is_exponent
    }

    fn is_digits(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    }

    fn create_failure(message: String) -> Error {
        Error::Field(FieldFailure {
            variant: None,
            message,
        })
    }
}
