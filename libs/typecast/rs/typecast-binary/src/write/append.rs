use typecast_core::{Append, Encode, StringLayout};
use typedef_core::{Fixed32, Fixed64};

use crate::encoding::varint::{CONTINUATION, Varuint, ZigZag};
use crate::{Binary, BinaryWriter, EncodeFailure, Error};

const ERR_TOO_LONG: EncodeFailure = EncodeFailure::LengthOverflow;

impl BinaryWriter {
    pub fn start_append(output: Append<'_>) -> BinaryOutput<'_> {
        BinaryOutput(output)
    }
}

pub struct BinaryOutput<'a>(Append<'a>);

impl BinaryOutput<'_> {
    pub fn minor(&self) -> u16 {
        self.0.minor()
    }

    pub fn write_value<T: Encode<Binary> + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        value.encode_append(self.0.reborrow(self.minor(), self.0.layout()))
    }

    pub fn write_at_minor<T>(
        &mut self,
        minor: u16,
        write: impl FnOnce(&mut BinaryOutput<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        write(&mut BinaryOutput(self.0.reborrow(minor, self.0.layout())))
    }

    pub fn with_string_layout<T>(
        &mut self,
        layout: &'static StringLayout,
        write: impl FnOnce(&mut BinaryOutput<'_>) -> T,
    ) -> T {
        write(&mut BinaryOutput(self.0.reborrow(self.minor(), layout)))
    }

    pub fn reserve_fixed(&mut self, len: usize) -> Option<&mut [u8]> {
        self.0.write_zeroes(len)
    }

    #[inline]
    pub fn write_raw(&mut self, value: &[u8]) {
        self.0.write_raw(value);
    }

    #[inline]
    pub fn write_byte(&mut self, byte: u8) {
        self.0.write_byte(byte);
    }

    pub(crate) fn write_bytes(&mut self, value: &[u8]) -> Result<(), Error> {
        self.write_length(value.len())?;
        self.write_raw(value);

        Ok(())
    }

    #[inline]
    pub(crate) fn write_bool(&mut self, value: bool) {
        self.write_byte(u8::from(value));
    }

    /// Writes `items` as `ceil(items.len() / 8)` LSB-first bit-packed bytes.
    pub fn write_bool_bits(&mut self, items: &[bool]) {
        let byte_len = items.len().div_ceil(8);
        let Some(bytes) = self.0.write_zeroes(byte_len) else {
            return;
        };

        for (index, &value) in items.iter().enumerate() {
            if value {
                bytes[index >> 3] |= 1 << (index & 7);
            }
        }
    }

    /// Writes `items` as `ceil(items.len() / 4)` 2-bit packed bytes (`00`=null, `10`=false, `11`=true).
    pub fn write_nullable_bool_bits(&mut self, items: &[Option<bool>]) {
        let byte_len = items.len().div_ceil(4);
        let Some(bytes) = self.0.write_zeroes(byte_len) else {
            return;
        };

        for (index, &value) in items.iter().enumerate() {
            let code: u8 = match value {
                None => 0b00,
                Some(false) => 0b10,
                Some(true) => 0b11,
            };

            bytes[index >> 2] |= code << ((index & 3) * 2);
        }
    }

    /// Writes `ceil(count / 8)` presence bitset bytes for `list<T?>`.
    pub fn write_presence_bits(&mut self, count: usize, is_present: impl Fn(usize) -> bool) {
        let byte_len = count.div_ceil(8);
        let Some(bytes) = self.0.write_zeroes(byte_len) else {
            return;
        };

        for index in 0..count {
            if is_present(index) {
                bytes[index >> 3] |= 1 << (index & 7);
            }
        }
    }

    pub(crate) fn write_i8_slice(&mut self, items: &[i8]) {
        self.0
            .write_iter(items.len(), items.iter().copied().map(i8::cast_unsigned));
    }

    pub(crate) fn write_f32_slice(&mut self, items: &[f32]) {
        self.write_fixed_items(items, f32::to_le_bytes);
    }

    pub(crate) fn write_f64_slice(&mut self, items: &[f64]) {
        self.write_fixed_items(items, f64::to_le_bytes);
    }

    pub(crate) fn write_fixed32_slice(&mut self, items: &[Fixed32]) {
        self.write_fixed_items(items, |value| value.0.to_le_bytes());
    }

    pub(crate) fn write_fixed64_slice(&mut self, items: &[Fixed64]) {
        self.write_fixed_items(items, |value| value.0.to_le_bytes());
    }

    fn write_fixed_items<T: Copy, const N: usize>(
        &mut self,
        items: &[T],
        encode: impl Fn(T) -> [u8; N],
    ) {
        let Some(bytes) = self.0.write_zeroes(items.len() * N) else {
            return;
        };
        let (chunks, _) = bytes.as_chunks_mut::<N>();

        for (chunk, &item) in chunks.iter_mut().zip(items) {
            *chunk = encode(item);
        }
    }

    #[inline]
    pub fn write_varuint(&mut self, value: u64) {
        if value < u64::from(CONTINUATION) {
            self.write_byte(value.to_le_bytes()[0]);
        } else if value < (1 << 14) {
            self.write_raw(&[
                0x80 | (value.to_le_bytes()[0] & 0x3f),
                (value >> 6).to_le_bytes()[0],
            ]);
        } else {
            self.write_large_varuint(value);
        }
    }

    #[cold]
    #[inline(never)]
    fn write_large_varuint(&mut self, value: u64) {
        self.write_raw(Varuint::new(value).as_bytes());
    }

    #[inline]
    pub fn write_varint(&mut self, value: i64) {
        self.write_varuint(value.zigzag());
    }

    #[inline]
    pub fn write_length(&mut self, length: usize) -> Result<(), Error> {
        let length = BinaryWriter::validate_length(length)?;

        self.write_varuint(u64::from(length));

        Ok(())
    }

    /// Counts UTF-16 code units of `value` and returns `(units, is_ascii)`.
    #[must_use]
    pub fn count_utf16_units(value: &str) -> (usize, bool) {
        if value.is_ascii() {
            (value.len(), true)
        } else {
            (value.encode_utf16().count(), false)
        }
    }

    /// Writes `units * 2` UTF-16LE bytes without a length prefix.
    pub fn write_utf16_le_body(
        &mut self,
        value: &str,
        units: usize,
        ascii: bool,
    ) -> Result<(), Error> {
        let length = units.checked_mul(2).ok_or(Error::Encode(ERR_TOO_LONG))?;
        let Some(bytes) = self.0.write_zeroes(length) else {
            return Ok(());
        };
        let (pairs, _) = bytes.as_chunks_mut::<2>();

        if ascii {
            for (pair, &byte) in pairs.iter_mut().zip(value.as_bytes()) {
                *pair = [byte, 0];
            }
        } else {
            for (pair, unit) in pairs.iter_mut().zip(value.encode_utf16()) {
                *pair = unit.to_le_bytes();
            }
        }

        Ok(())
    }

    pub(crate) fn write_utf16_le(&mut self, value: &str) -> Result<(), Error> {
        let (units, ascii) = Self::count_utf16_units(value);

        self.write_length(units)?;

        self.write_utf16_le_body(value, units, ascii)
    }

    pub(crate) fn write_string(&mut self, value: &str) -> Result<(), Error> {
        if matches!(self.0.layout(), StringLayout::Utf16Le) {
            return self.write_utf16_le(value);
        }

        self.write_length(value.len())?;
        self.write_raw(value.as_bytes());

        Ok(())
    }

    pub(crate) fn write_char(&mut self, value: char) {
        self.write_varuint(u64::from(u32::from(value)));
    }

    #[inline]
    pub fn write_u8(&mut self, value: u8) {
        self.write_byte(value);
    }

    #[inline]
    pub(crate) fn write_i8(&mut self, value: i8) {
        self.write_raw(&value.to_le_bytes());
    }

    #[inline]
    pub(crate) fn write_u16(&mut self, value: u16) {
        self.write_varuint(u64::from(value));
    }

    #[inline]
    pub fn write_u32(&mut self, value: u32) {
        self.write_varuint(u64::from(value));
    }

    #[inline]
    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_varuint(value);
    }

    #[inline]
    pub(crate) fn write_i16(&mut self, value: i16) {
        self.write_varint(i64::from(value));
    }

    #[inline]
    pub(crate) fn write_i32(&mut self, value: i32) {
        self.write_varint(i64::from(value));
    }

    #[inline]
    pub(crate) fn write_i64(&mut self, value: i64) {
        self.write_varint(value);
    }

    pub(crate) fn write_f32(&mut self, value: f32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_f64(&mut self, value: f64) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_fixed16(&mut self, value: u16) {
        self.write_raw(&value.to_le_bytes());
    }

    pub fn write_fixed32(&mut self, value: u32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_fixed64(&mut self, value: u64) {
        self.write_raw(&value.to_le_bytes());
    }
}
