use typecast_core::StringLayout;

use crate::encoding::varint::{CONTINUATION, Varuint, ZigZag};
use crate::error::{EncodeFailure, Error};

const ERR_TOO_LONG: EncodeFailure = EncodeFailure::LengthOverflow;

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct BinaryWriter {
    bytes: Vec<u8>,
    minor: u16,
    length_bytes: u8,
    pub(crate) string_layout: &'static StringLayout,
}

impl Default for BinaryWriter {
    fn default() -> Self {
        Self::with_capacity(0)
    }
}

impl BinaryWriter {
    pub const NEWEST_MINOR: u16 = typecast_core::NEWEST_MINOR;

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
            string_layout: &StringLayout::Utf8,
            minor: Self::NEWEST_MINOR,
            length_bytes: 1,
        }
    }

    #[must_use]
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
        let importer_minor = std::mem::replace(&mut self.minor, minor);
        let result = write(self);

        self.minor = importer_minor;

        result
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
    }

    pub fn from_vec(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            string_layout: &StringLayout::Utf8,
            minor: Self::NEWEST_MINOR,
            length_bytes: 1,
        }
    }

    pub fn bytes_mut(&mut self) -> &mut Vec<u8> {
        &mut self.bytes
    }

    pub fn replace_bytes(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        std::mem::replace(&mut self.bytes, bytes)
    }

    pub fn pad(&mut self, count: usize) {
        self.bytes.resize(self.bytes.len() + count, 0);
    }

    pub fn truncate(&mut self, length: usize) {
        self.bytes.truncate(length);
    }

    pub fn remove_front(&mut self, length: usize) {
        self.bytes.drain(..length);
    }

    pub fn patch(&mut self, offset: usize, bytes: &[u8]) {
        self.bytes[offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    /// Completed by [`Self::finish_reserved_length`].
    pub fn reserve_length(&mut self) -> usize {
        let offset = self.bytes.len();

        match self.length_bytes {
            1 => self.bytes.push(0),
            bytes => self.bytes.resize(offset + usize::from(bytes), 0),
        }

        offset
    }

    pub fn finish_reserved_length(&mut self, offset: usize) -> Result<(), Error> {
        let header_len = usize::from(self.length_bytes);
        let length = Self::validate_length(self.bytes.len() - offset - header_len)?;

        if header_len == 1 && length < u32::from(CONTINUATION) {
            self.bytes[offset] = length.to_le_bytes()[0];

            return Ok(());
        }

        let header = Varuint::new(u64::from(length));
        let header = header.as_bytes();
        let size = header.len();

        if size != header_len {
            let start = offset + header_len;

            if size > header_len {
                self.bytes
                    .splice(start..start, std::iter::repeat_n(0, size - header_len));
            } else {
                self.bytes.drain(offset + size..start);
            }

            self.length_bytes = u8::try_from(size).expect("a varuint takes at most 10 bytes");
        }

        self.bytes[offset..offset + size].copy_from_slice(header);

        Ok(())
    }

    pub fn write_byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn write_raw(&mut self, value: &[u8]) {
        self.bytes.extend_from_slice(value);
    }

    pub fn write_bytes(&mut self, value: &[u8]) -> Result<(), Error> {
        self.write_length(value.len())?;
        self.write_raw(value);

        Ok(())
    }

    pub fn write_bool(&mut self, value: bool) {
        self.write_byte(u8::from(value));
    }

    pub(crate) fn write_bool_slice(&mut self, items: &[bool]) {
        self.bytes.extend(items.iter().copied().map(u8::from));
    }

    pub(crate) fn write_i8_slice(&mut self, items: &[i8]) {
        self.bytes
            .extend(items.iter().copied().map(i8::cast_unsigned));
    }

    pub(crate) fn write_f32_slice(&mut self, items: &[f32]) {
        self.write_fixed_items(items, f32::to_le_bytes);
    }

    pub(crate) fn write_f64_slice(&mut self, items: &[f64]) {
        self.write_fixed_items(items, f64::to_le_bytes);
    }

    fn write_fixed_items<T: Copy, const N: usize>(
        &mut self,
        items: &[T],
        encode: impl Fn(T) -> [u8; N],
    ) {
        let start = self.bytes.len();
        self.pad(items.len() * N);
        let (chunks, _) = self.bytes[start..].as_chunks_mut::<N>();
        for (chunk, &item) in chunks.iter_mut().zip(items) {
            *chunk = encode(item);
        }
    }

    pub fn write_varuint(&mut self, value: u64) {
        if value < u64::from(CONTINUATION) {
            self.bytes.push(value.to_le_bytes()[0]);
        } else {
            self.bytes.extend_from_slice(Varuint::new(value).as_bytes());
        }
    }

    pub fn write_varint(&mut self, value: i64) {
        self.write_varuint(value.zigzag());
    }

    pub fn write_length(&mut self, length: usize) -> Result<(), Error> {
        let length = Self::validate_length(length)?;

        self.write_varuint(u64::from(length));

        Ok(())
    }

    pub fn with_string_layout<T>(
        &mut self,
        layout: &'static StringLayout,
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.string_layout, layout);
        let result = write(self);
        self.string_layout = previous;
        result
    }

    pub fn write_utf16_le(&mut self, value: &str) -> Result<(), Error> {
        let length = value
            .encode_utf16()
            .count()
            .checked_mul(2)
            .ok_or(Error::Encode(ERR_TOO_LONG))?;
        self.write_length(length)?;
        self.bytes.reserve(length);
        for unit in value.encode_utf16() {
            self.bytes.extend_from_slice(&unit.to_le_bytes());
        }
        Ok(())
    }

    pub fn write_string(&mut self, value: &str) -> Result<(), Error> {
        if matches!(self.string_layout, StringLayout::Utf16Le) {
            return self.write_utf16_le(value);
        }
        self.write_length(value.len())?;
        self.write_raw(value.as_bytes());

        Ok(())
    }

    pub fn write_char(&mut self, value: char) {
        self.write_varuint(u64::from(u32::from(value)));
    }

    pub fn write_u8(&mut self, value: u8) {
        self.write_byte(value);
    }

    pub fn write_i8(&mut self, value: i8) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_u16(&mut self, value: u16) {
        self.write_varuint(u64::from(value));
    }

    pub fn write_u32(&mut self, value: u32) {
        self.write_varuint(u64::from(value));
    }

    pub fn write_u64(&mut self, value: u64) {
        self.write_varuint(value);
    }

    pub fn write_i16(&mut self, value: i16) {
        self.write_varint(i64::from(value));
    }

    pub fn write_i32(&mut self, value: i32) {
        self.write_varint(i64::from(value));
    }

    pub fn write_i64(&mut self, value: i64) {
        self.write_varint(value);
    }

    pub fn write_f32(&mut self, value: f32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_f64(&mut self, value: f64) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_fixed32(&mut self, value: u32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_fixed64(&mut self, value: u64) {
        self.write_raw(&value.to_le_bytes());
    }

    fn validate_length(length: usize) -> Result<u32, Error> {
        u32::try_from(length).map_err(|_| Error::Encode(ERR_TOO_LONG))
    }
}
