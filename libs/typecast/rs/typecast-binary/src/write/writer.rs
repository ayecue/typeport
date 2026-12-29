use typecast_core::{Append, Codec, Encode, StringLayout};

use super::append::BinaryOutput;
use crate::Binary;
use crate::encoding::varint::{CONTINUATION, Varuint};
use crate::error::{EncodeFailure, Error};

const ERR_TOO_LONG: EncodeFailure = EncodeFailure::LengthOverflow;

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct BinaryWriter {
    bytes: Vec<u8>,
    limit: usize,
    overflow: usize,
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
            limit: usize::MAX,
            overflow: 0,
            string_layout: &StringLayout::Utf8,
            minor: Self::NEWEST_MINOR,
            length_bytes: 1,
        }
    }

    #[must_use]
    pub fn minor(&self) -> u16 {
        self.minor
    }

    #[inline]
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

    #[inline]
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
            limit: usize::MAX,
            overflow: 0,
            string_layout: &StringLayout::Utf8,
            minor: Self::NEWEST_MINOR,
            length_bytes: 1,
        }
    }

    pub fn encode_bounded<E>(
        limit: usize,
        encode: impl FnOnce(&mut Self) -> Result<(), E>,
    ) -> Result<Option<Vec<u8>>, E> {
        let mut writer = Self {
            limit,
            ..Self::new()
        };
        let result = encode(&mut writer);

        if writer.overflow != 0 || writer.len() > limit {
            return Ok(None);
        }

        result.map(|()| Some(writer.bytes))
    }

    #[inline]
    fn fits(&mut self, additional: usize) -> bool {
        // Prefix reservations and padding count toward the same attempted end as encoded values.
        if self.overflow != 0 {
            self.overflow = self.overflow.saturating_add(additional);

            return false;
        }

        if additional <= self.limit.saturating_sub(self.bytes.len()) {
            return true;
        }

        self.overflow = self.bytes.len().saturating_add(additional);

        false
    }

    /// Returns the attempted end offset when a write exceeds the local limit.
    /// A tighter enclosing bound still reports overflow to its own caller.
    #[inline]
    pub fn write_with_limit<T>(
        &mut self,
        additional: usize,
        write: impl FnOnce(&mut Self) -> T,
    ) -> Result<T, usize> {
        let end = self.len().saturating_add(additional);

        if end >= self.limit || self.overflow != 0 {
            return Ok(write(self));
        }

        let limit = self.limit;
        let guard = LimitGuard {
            writer: self,
            limit,
        };

        guard.writer.limit = end;

        let result = write(guard.writer);
        let overflow = guard.writer.overflow;

        guard.writer.limit = limit;

        if overflow == 0 {
            std::mem::forget(guard);

            Ok(result)
        } else {
            guard.writer.overflow = 0;
            std::mem::forget(guard);

            Err(overflow)
        }
    }

    #[inline]
    pub fn bytes_mut(&mut self) -> &mut Vec<u8> {
        &mut self.bytes
    }

    pub fn replace_bytes(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        std::mem::replace(&mut self.bytes, bytes)
    }

    pub fn pad(&mut self, count: usize) {
        if !self.fits(count) {
            return;
        }

        self.bytes.resize(self.bytes.len() + count, 0);
    }

    pub fn truncate(&mut self, length: usize) {
        self.bytes.truncate(length);
    }

    pub fn remove_front(&mut self, length: usize) {
        self.bytes.drain(..length);
    }

    pub fn patch(&mut self, offset: usize, bytes: &[u8]) {
        if self.overflow != 0 {
            return;
        }

        self.bytes[offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    /// Completed by [`Self::finish_reserved_length`].
    #[inline]
    pub fn reserve_length(&mut self) -> usize {
        let offset = self.bytes.len();

        if !self.fits(usize::from(self.length_bytes)) {
            return offset;
        }

        match self.length_bytes {
            1 => self.bytes.push(0),
            bytes => self.bytes.resize(offset + usize::from(bytes), 0),
        }

        offset
    }

    /// Reserves a fixed 1-byte length slot completed by [`Self::finish_one_byte_length`].
    /// Unlike [`Self::reserve_length`], this never reads or mutates the adaptive `length_bytes`
    /// hint, so nested reservations (such as a packed frame and its items) cannot interfere.
    #[inline]
    pub fn reserve_one_byte_length(&mut self) -> usize {
        let offset = self.bytes.len();

        if !self.fits(1) {
            return offset;
        }

        self.bytes.push(0);

        offset
    }

    /// Completes a 1-byte reservation created by [`Self::reserve_one_byte_length`].
    #[inline]
    pub fn finish_one_byte_length(&mut self, offset: usize) -> Result<(), Error> {
        if self.overflow == 0 {
            let length = self.bytes.len() - offset - 1;

            if length < usize::from(CONTINUATION) {
                self.bytes[offset] = length.to_le_bytes()[0];

                return Ok(());
            }
        }

        self.finish_length_header_with(offset, 1, false)
    }

    #[inline]
    pub fn finish_reserved_length(&mut self, offset: usize) -> Result<(), Error> {
        if self.overflow == 0 && self.length_bytes == 1 {
            let length = self.bytes.len() - offset - 1;

            if length < usize::from(CONTINUATION) {
                self.bytes[offset] = length.to_le_bytes()[0];

                return Ok(());
            }
        }

        self.finish_length_header_with(offset, usize::from(self.length_bytes), true)
    }

    #[cold]
    #[inline(never)]
    fn finish_length_header_with(
        &mut self,
        offset: usize,
        header_len: usize,
        adapt: bool,
    ) -> Result<(), Error> {
        if self.overflow != 0 {
            return Err(Error::Encode(ERR_TOO_LONG));
        }

        let length = Self::validate_length(self.bytes.len() - offset - header_len)?;

        let header = Varuint::new(u64::from(length));
        let header = header.as_bytes();
        let size = header.len();

        if size != header_len {
            let start = offset + header_len;

            if size > header_len {
                if !self.fits(size - header_len) {
                    return Err(Error::Encode(ERR_TOO_LONG));
                }

                self.bytes
                    .splice(start..start, std::iter::repeat_n(0, size - header_len));
            } else {
                self.bytes.drain(offset + size..start);
            }

            if adapt {
                self.length_bytes = u8::try_from(size).expect("a varuint takes at most 9 bytes");
            }
        }

        self.bytes[offset..offset + size].copy_from_slice(header);

        Ok(())
    }

    /// Appends a complete value or restores the previous bytes, including on unwind.
    /// [`Self::write_with_limit`] or [`Self::encode_bounded`] reports a size limit exceeded by a
    /// successfully encoded value, even when this method returned `Ok(())`.
    #[inline]
    pub fn append<T: Encode<Binary> + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.append_with_layout::<Binary, _>(value, self.string_layout)
    }

    /// If the encoder returns an error, discard both its partial bytes and its attempted size.
    /// Otherwise the enclosing limit would hide the codec error behind the size of a value it never produced.
    #[inline]
    pub fn append_with_layout<C: Codec, T: Encode<C> + ?Sized>(
        &mut self,
        value: &T,
        layout: &'static StringLayout,
    ) -> Result<(), C::Error> {
        let mut guard = AppendGuard {
            start: self.len(),
            bytes: &mut self.bytes,
            committed: false,
        };
        let mut overflow = self.overflow;

        value.encode_append(Append::new(
            guard.bytes,
            self.limit,
            &mut overflow,
            self.minor,
            layout,
        ))?;
        self.overflow = overflow;
        if overflow == 0 {
            std::mem::forget(guard);
        } else {
            guard.committed = false;
        }

        Ok(())
    }

    #[inline]
    pub(crate) fn output(&mut self) -> BinaryOutput<'_> {
        Self::start_append(Append::new(
            &mut self.bytes,
            self.limit,
            &mut self.overflow,
            self.minor,
            self.string_layout,
        ))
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

    #[inline]
    pub fn write_byte(&mut self, value: u8) {
        self.output().write_byte(value);
    }

    #[inline]
    pub fn write_raw(&mut self, value: &[u8]) {
        self.output().write_raw(value);
    }

    pub fn write_bytes(&mut self, value: &[u8]) -> Result<(), Error> {
        self.output().write_bytes(value)
    }

    pub fn write_bool(&mut self, value: bool) {
        self.output().write_bool(value);
    }

    pub fn write_varuint(&mut self, value: u64) {
        self.output().write_varuint(value);
    }

    pub fn write_varint(&mut self, value: i64) {
        self.output().write_varint(value);
    }

    pub fn write_length(&mut self, length: usize) -> Result<(), Error> {
        self.output().write_length(length)
    }

    pub fn write_utf16_le(&mut self, value: &str) -> Result<(), Error> {
        self.output().write_utf16_le(value)
    }

    pub fn write_string(&mut self, value: &str) -> Result<(), Error> {
        self.output().write_string(value)
    }

    pub fn write_char(&mut self, value: char) {
        self.output().write_char(value);
    }

    pub fn write_u8(&mut self, value: u8) {
        self.output().write_u8(value);
    }

    pub fn write_i8(&mut self, value: i8) {
        self.output().write_i8(value);
    }

    pub fn write_u16(&mut self, value: u16) {
        self.output().write_u16(value);
    }

    #[inline]
    pub fn write_u32(&mut self, value: u32) {
        self.output().write_u32(value);
    }

    pub fn write_u64(&mut self, value: u64) {
        self.output().write_u64(value);
    }

    pub fn write_i16(&mut self, value: i16) {
        self.output().write_i16(value);
    }

    pub fn write_i32(&mut self, value: i32) {
        self.output().write_i32(value);
    }

    pub fn write_i64(&mut self, value: i64) {
        self.output().write_i64(value);
    }

    pub fn write_f32(&mut self, value: f32) {
        self.output().write_f32(value);
    }

    pub fn write_f64(&mut self, value: f64) {
        self.output().write_f64(value);
    }

    pub fn write_fixed16(&mut self, value: u16) {
        self.output().write_fixed16(value);
    }

    pub fn write_fixed32(&mut self, value: u32) {
        self.output().write_fixed32(value);
    }

    pub fn write_bool_bits(&mut self, items: &[bool]) {
        self.output().write_bool_bits(items);
    }

    pub fn write_nullable_bool_bits(&mut self, items: &[Option<bool>]) {
        self.output().write_nullable_bool_bits(items);
    }

    pub fn write_presence_bits(&mut self, count: usize, is_present: impl Fn(usize) -> bool) {
        self.output().write_presence_bits(count, is_present);
    }

    pub fn write_utf16_le_body(
        &mut self,
        value: &str,
        units: usize,
        ascii: bool,
    ) -> Result<(), Error> {
        self.output().write_utf16_le_body(value, units, ascii)
    }

    pub fn reserve_fixed(&mut self, len: usize) -> Option<&mut [u8]> {
        if !self.fits(len) {
            return None;
        }

        let start = self.bytes.len();

        self.bytes.resize(start + len, 0);

        Some(&mut self.bytes[start..])
    }

    pub fn write_fixed64(&mut self, value: u64) {
        self.output().write_fixed64(value);
    }

    pub(super) fn validate_length(length: usize) -> Result<u32, Error> {
        u32::try_from(length).map_err(|_| Error::Encode(ERR_TOO_LONG))
    }
}

struct AppendGuard<'a> {
    bytes: &'a mut Vec<u8>,
    start: usize,
    committed: bool,
}

impl Drop for AppendGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.bytes.truncate(self.start);
        }
    }
}

struct LimitGuard<'a> {
    writer: &'a mut BinaryWriter,
    limit: usize,
}

impl Drop for LimitGuard<'_> {
    fn drop(&mut self) {
        self.writer.limit = self.limit;
        self.writer.overflow = 0;
    }
}
