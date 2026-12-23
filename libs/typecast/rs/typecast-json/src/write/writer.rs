use std::io::Write as _;

use crate::error::{EncodeFailure, Error};

/// Compact JSON, without whitespace.
#[derive(Debug)]
pub struct JsonWriter {
    bytes: Vec<u8>,
    minor: u16,
    /// Per open array or object, whether a comma precedes its next element.
    comma_flags: Vec<bool>,
    has_key: bool,
}

impl Default for JsonWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonWriter {
    pub fn new() -> Self {
        Self::from_vec(Vec::new())
    }

    pub fn from_vec(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            minor: typecast_core::NEWEST_MINOR,
            comma_flags: Vec::new(),
            has_key: false,
        }
    }

    pub fn minor(&self) -> u16 {
        self.minor
    }

    pub fn set_minor(&mut self, minor: u16) {
        self.minor = minor;
    }

    /// Restores the writer's minor after `write`.
    pub fn write_at_minor<T>(
        &mut self,
        minor: u16,
        write: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let previous_minor = std::mem::replace(&mut self.minor, minor);
        let result = write(self);

        self.minor = previous_minor;

        result
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
        self.comma_flags.clear();
        self.has_key = false;
    }

    pub fn begin_object(&mut self) {
        self.begin_value();
        self.bytes.push(b'{');
        self.comma_flags.push(false);
    }

    pub fn end_object(&mut self) {
        self.comma_flags.pop();
        self.bytes.push(b'}');
    }

    pub fn begin_array(&mut self) {
        self.begin_value();
        self.bytes.push(b'[');
        self.comma_flags.push(false);
    }

    pub fn end_array(&mut self) {
        self.comma_flags.pop();
        self.bytes.push(b']');
    }

    pub fn write_key(&mut self, key: &str) {
        self.begin_value();
        self.write_string_literal(key);
        self.bytes.push(b':');
        self.has_key = true;
    }

    pub fn write_null(&mut self) {
        self.begin_value();
        self.bytes.extend_from_slice(b"null");
    }

    pub fn write_bool(&mut self, value: bool) {
        self.begin_value();
        self.bytes
            .extend_from_slice(if value { b"true" } else { b"false" });
    }

    pub fn write_string(&mut self, value: &str) {
        self.begin_value();
        self.write_string_literal(value);
    }

    pub fn write_i64(&mut self, value: i64) {
        self.begin_value();
        self.bytes
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.begin_value();
        self.bytes
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
    }

    pub fn write_f64(&mut self, value: f64) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error::Encode(EncodeFailure::NonFinite));
        }

        self.begin_value();

        let mut buffer = ryu::Buffer::new();
        let text = buffer.format_finite(value);

        if text.contains('e') {
            write!(self.bytes, "{value}").expect("a number formats");
        } else {
            self.bytes
                .extend_from_slice(text.strip_suffix(".0").unwrap_or(text).as_bytes());
        }

        Ok(())
    }

    /// Writes the shortest decimal that parses back to the same `f32`, which can have fewer digits than as an `f64`.
    pub(crate) fn write_f32(&mut self, value: f32) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error::Encode(EncodeFailure::NonFinite));
        }

        self.begin_value();
        write!(self.bytes, "{value}").expect("a number formats");

        Ok(())
    }

    fn begin_value(&mut self) {
        if self.has_key {
            self.has_key = false;

            return;
        }

        if let Some(comma) = self.comma_flags.last_mut() {
            if *comma {
                self.bytes.push(b',');
            }

            *comma = true;
        }
    }

    fn write_string_literal(&mut self, text: &str) {
        const HEX: &[u8; 16] = b"0123456789abcdef";

        self.bytes.push(b'"');

        let bytes = text.as_bytes();
        let mut start = 0;

        for (index, &byte) in bytes.iter().enumerate() {
            if !ESCAPE_TABLE[usize::from(byte)] {
                continue;
            }

            let escape: &[u8] = match byte {
                b'"' => b"\\\"",
                b'\\' => b"\\\\",
                b'\n' => b"\\n",
                b'\r' => b"\\r",
                b'\t' => b"\\t",
                0x08 => b"\\b",
                0x0c => b"\\f",
                _ => &[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    HEX[usize::from(byte >> 4)],
                    HEX[usize::from(byte & 0xf)],
                ],
            };

            self.bytes.extend_from_slice(&bytes[start..index]);
            self.bytes.extend_from_slice(escape);
            start = index + 1;
        }

        self.bytes.extend_from_slice(&bytes[start..]);
        self.bytes.push(b'"');
    }
}

const ESCAPE_TABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;

    while byte < 0x20 {
        table[byte] = true;
        byte += 1;
    }

    table[b'"' as usize] = true;
    table[b'\\' as usize] = true;

    table
};
