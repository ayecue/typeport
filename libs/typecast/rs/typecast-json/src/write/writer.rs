use std::io::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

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

    pub(crate) fn write_quoted_ascii(&mut self, value: &[u8]) {
        self.begin_value();
        self.bytes.reserve(value.len() + 2);
        self.bytes.push(b'"');
        self.bytes.extend_from_slice(value);
        self.bytes.push(b'"');
    }

    pub(crate) fn write_base64(&mut self, value: &[u8]) {
        self.begin_value();

        let encoded_len =
            base64::encoded_len(value.len(), true).expect("encoded base64 fits in usize");

        self.bytes.reserve(encoded_len + 2);
        self.bytes.push(b'"');

        let start = self.bytes.len();

        self.bytes.resize(start + encoded_len, 0);

        let written = STANDARD
            .encode_slice(value, &mut self.bytes[start..])
            .expect("the preallocated buffer holds the base64 output");

        self.bytes.truncate(start + written);
        self.bytes.push(b'"');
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

    #[inline]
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
        let bytes = text.as_bytes();

        self.bytes.reserve(bytes.len() + 2);
        self.bytes.push(b'"');

        let mut start = 0;

        loop {
            let index = Self::find_escape(bytes, start);

            if index > start {
                self.bytes.extend_from_slice(&bytes[start..index]);
            }

            if index >= bytes.len() {
                break;
            }

            Self::push_escape(&mut self.bytes, bytes[index]);
            start = index + 1;

            // Consume adjacent escapes without re-entering the 8-byte scanner.
            while let Some(&byte) = bytes.get(start) {
                if !ESCAPE_TABLE[usize::from(byte)] {
                    break;
                }

                Self::push_escape(&mut self.bytes, byte);
                start += 1;
            }
        }

        self.bytes.push(b'"');
    }

    #[inline]
    fn find_escape(bytes: &[u8], start: usize) -> usize {
        const ONES: u64 = u64::from_le_bytes([0x01; 8]);
        const HIGH_BITS: u64 = u64::from_le_bytes([0x80; 8]);
        const QUOTES: u64 = u64::from_le_bytes([b'"'; 8]);
        const BACKSLASHES: u64 = u64::from_le_bytes([b'\\'; 8]);
        const SPACES: u64 = u64::from_le_bytes([0x20; 8]);

        let mut index = start;

        while let Some(chunk) = bytes.get(index..index + 8) {
            let word = u64::from_le_bytes(chunk.try_into().expect("the chunk has eight bytes"));
            let quote_mask = (word ^ QUOTES).wrapping_sub(ONES) & !(word ^ QUOTES);
            let backslash_mask = (word ^ BACKSLASHES).wrapping_sub(ONES) & !(word ^ BACKSLASHES);
            let control_mask = word.wrapping_sub(SPACES) & !word;
            let hits = (quote_mask | backslash_mask | control_mask) & HIGH_BITS;

            if hits != 0 {
                return index + ((hits.trailing_zeros() as usize) >> 3);
            }

            index += 8;
        }

        while let Some(&byte) = bytes.get(index) {
            if ESCAPE_TABLE[usize::from(byte)] {
                return index;
            }

            index += 1;
        }

        index
    }

    #[inline]
    fn push_escape(output: &mut Vec<u8>, byte: u8) {
        const HEX: &[u8; 16] = b"0123456789abcdef";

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

        output.extend_from_slice(escape);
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
