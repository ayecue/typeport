use typecast_core::{Append, Encode, StringLayout};
use typedef_core::{Fixed32, Fixed64};

use crate::encoding::varint::{CONTINUATION, SHIFT, Varuint, ZigZag};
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

    pub fn write_raw(&mut self, value: &[u8]) {
        self.0.write_raw(value);
    }

    pub(crate) fn write_byte(&mut self, byte: u8) {
        self.0.write_byte(byte);
    }

    pub(crate) fn write_bytes(&mut self, value: &[u8]) -> Result<(), Error> {
        self.write_length(value.len())?;
        self.write_raw(value);

        Ok(())
    }

    pub(crate) fn write_bool(&mut self, value: bool) {
        self.write_byte(u8::from(value));
    }

    pub(crate) fn write_bool_slice(&mut self, items: &[bool]) {
        self.0
            .write_iter(items.len(), items.iter().copied().map(u8::from));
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
    pub(crate) fn write_varuint(&mut self, value: u64) {
        if value < u64::from(CONTINUATION) {
            self.write_byte(value.to_le_bytes()[0]);
        } else {
            self.write_multibyte_varuint(value);
        }
    }

    #[inline(never)]
    fn write_multibyte_varuint(&mut self, value: u64) {
        if value >> SHIFT < u64::from(CONTINUATION) {
            self.write_raw(&[
                value.to_le_bytes()[0] | CONTINUATION,
                (value >> SHIFT).to_le_bytes()[0],
            ]);
        } else {
            self.write_raw(Varuint::new(value).as_bytes());
        }
    }

    pub(crate) fn write_varint(&mut self, value: i64) {
        self.write_varuint(value.zigzag());
    }

    pub(crate) fn write_length(&mut self, length: usize) -> Result<(), Error> {
        let length = BinaryWriter::validate_length(length)?;

        self.write_varuint(u64::from(length));

        Ok(())
    }

    pub(crate) fn write_utf16_le(&mut self, value: &str) -> Result<(), Error> {
        let ascii = value.is_ascii();
        let units = if ascii {
            value.len()
        } else {
            value.encode_utf16().count()
        };
        let length = units.checked_mul(2).ok_or(Error::Encode(ERR_TOO_LONG))?;

        self.write_length(length)?;

        // As with UTF-8, the enclosing writer reports insufficient space separately from invalid lengths.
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

    pub(crate) fn write_u8(&mut self, value: u8) {
        self.write_byte(value);
    }

    pub(crate) fn write_i8(&mut self, value: i8) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_u16(&mut self, value: u16) {
        self.write_varuint(u64::from(value));
    }

    pub fn write_u32(&mut self, value: u32) {
        self.write_varuint(u64::from(value));
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_varuint(value);
    }

    pub(crate) fn write_i16(&mut self, value: i16) {
        self.write_varint(i64::from(value));
    }

    pub(crate) fn write_i32(&mut self, value: i32) {
        self.write_varint(i64::from(value));
    }

    pub(crate) fn write_i64(&mut self, value: i64) {
        self.write_varint(value);
    }

    pub(crate) fn write_f32(&mut self, value: f32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_f64(&mut self, value: f64) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_fixed32(&mut self, value: u32) {
        self.write_raw(&value.to_le_bytes());
    }

    pub(crate) fn write_fixed64(&mut self, value: u64) {
        self.write_raw(&value.to_le_bytes());
    }
}
