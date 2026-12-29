use std::fmt::Write as _;

use typecast_core::NEWEST_MINOR;

use crate::{EncodeFailure, Error, Escape, Unit};

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct TermbaseWriter {
    values: String,
    buffer: String,
    minor: u16,
}

impl Default for TermbaseWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl TermbaseWriter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            values: String::new(),
            buffer: String::new(),
            minor: NEWEST_MINOR,
        }
    }

    #[must_use]
    pub fn minor(&self) -> u16 {
        self.minor
    }

    pub fn set_minor(&mut self, minor: u16) {
        self.minor = minor;
    }

    #[must_use]
    pub fn create_unavailable_error(&self, item: &'static str, since: u16) -> Error {
        Error::Unavailable {
            item,
            since,
            minor: self.minor,
        }
    }

    #[must_use]
    pub fn values(&self) -> &str {
        &self.values
    }

    #[must_use]
    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    pub fn write_integer(&mut self, value: impl itoa::Integer) {
        if !self.values.is_empty() {
            self.values.push(',');
        }

        self.values.push_str(itoa::Buffer::new().format(value));
    }

    /// A finite number as the shortest decimal that reads back as the same double, without an exponent.
    pub fn write_float(&mut self, value: f64) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error::NonFinite);
        }

        if !self.values.is_empty() {
            self.values.push(',');
        }

        let mut buffer = ryu::Buffer::new();
        let text = buffer.format_finite(value);

        if text.contains('e') {
            let _ = write!(self.values, "{value}");
        } else {
            self.values
                .push_str(text.strip_suffix(".0").unwrap_or(text));
        }

        Ok(())
    }

    pub fn write_length(&mut self, length: usize) -> Result<(), Error> {
        let length =
            u32::try_from(length).map_err(|_| Error::Encode(EncodeFailure::LengthOverflow))?;

        self.write_integer(length);

        Ok(())
    }

    pub fn write_string(&mut self, value: &str) -> Result<(), Error> {
        let start = self.buffer.len();
        let length = Escape::write(value, &mut self.buffer);

        self.write_length(length)
            .inspect_err(|_| self.buffer.truncate(start))
    }

    pub fn write_units<T: Copy + Into<u64>>(&mut self, values: &[T]) -> Result<(), Error> {
        let start = self.buffer.len();

        for value in values {
            Unit::push_varuint(&mut self.buffer, (*value).into());
        }

        self.write_length(self.buffer[start..].chars().count())
    }

    /// `bytes` as a stream of bits in the strings, 15 per unit, low bits first; the last unit's unused high bits are
    /// 0. A reader needs the count of bytes.
    pub fn write_packed_bytes(&mut self, bytes: &[u8]) {
        let mut bits = 0_u32;
        let mut count = 0;

        for byte in bytes {
            bits |= u32::from(*byte) << count;
            count += 8;

            if count >= Unit::BITS {
                self.buffer.push(Unit::to_char(Self::to_unit(bits)));
                bits >>= Unit::BITS;
                count -= Unit::BITS;
            }
        }

        if count > 0 {
            self.buffer.push(Unit::to_char(Self::to_unit(bits)));
        }
    }

    fn to_unit(bits: u32) -> u16 {
        u16::try_from(bits & ((1 << Unit::BITS) - 1)).expect("a unit carries 15 bits")
    }
}
