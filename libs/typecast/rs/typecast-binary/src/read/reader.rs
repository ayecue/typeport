use typecast_core::StringLayout;

use crate::BinaryWriter;
use crate::encoding::varint::{CONTINUATION, UnZigZag, Varuint};
use crate::error::{DecodeFailure, Error};

const ERR_UNEXPECTED_END: DecodeFailure = DecodeFailure::InputEnd;
const ERR_TRAILING_INPUT: DecodeFailure = DecodeFailure::InputRemainder;
const ERR_TOO_LARGE: DecodeFailure = DecodeFailure::IntegerOverflow;
const ERR_INVALID_BOOLEAN: DecodeFailure = DecodeFailure::InvalidBoolean;
const ERR_INVALID_CHAR: DecodeFailure = DecodeFailure::InvalidCharacter;
const ERR_INVALID_FLAGS: DecodeFailure = DecodeFailure::InvalidFlags;
const ERR_INVALID_UTF8: DecodeFailure = DecodeFailure::InvalidUtf8;

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct BinaryReader<'a> {
    bytes: &'a [u8],
    position: usize,
    minor: u16,
    validates: bool,
    pub(crate) string_layout: &'static StringLayout,
}

impl<'a> BinaryReader<'a> {
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            position: 0,
            minor: BinaryWriter::NEWEST_MINOR,
            validates: false,
            string_layout: &StringLayout::Utf8,
        }
    }

    #[must_use]
    pub fn with_validation(mut self, validates: bool) -> Self {
        self.validates = validates;

        self
    }

    #[must_use]
    pub fn validates(&self) -> bool {
        self.validates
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

    /// Restores the reader's minor after `read`.
    pub fn read_at_minor<T>(
        &mut self,
        minor: u16,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let importer_minor = std::mem::replace(&mut self.minor, minor);
        let result = read(self);

        self.minor = importer_minor;

        result
    }

    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    #[must_use]
    pub fn unread_len(&self) -> usize {
        self.bytes.len() - self.position
    }

    pub fn verify_end(&self) -> Result<(), Error> {
        if self.unread_len() == 0 {
            Ok(())
        } else {
            Err(Self::create_error(ERR_TRAILING_INPUT))
        }
    }

    pub fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        if length > self.unread_len() {
            return Err(Self::create_error(ERR_UNEXPECTED_END));
        }

        let start = self.position;

        self.position += length;

        Ok(&self.bytes[start..self.position])
    }

    pub fn take_all(&mut self) -> &'a [u8] {
        let remainder = &self.bytes[self.position..];

        self.position = self.bytes.len();

        remainder
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let bytes = self.take(N)?;
        let mut array = [0; N];

        array.copy_from_slice(bytes);

        Ok(array)
    }

    pub fn read_byte(&mut self) -> Result<u8, Error> {
        let byte = *self
            .bytes
            .get(self.position)
            .ok_or_else(|| Self::create_error(ERR_UNEXPECTED_END))?;

        self.position += 1;

        Ok(byte)
    }

    pub fn read_flags(&mut self, mask: u8) -> Result<u8, Error> {
        self.read_flags_checked(mask, 0)
    }

    pub fn read_flags_checked(&mut self, mask: u8, canonical_pairs: u8) -> Result<u8, Error> {
        let flags = self.read_byte()?;

        Self::validate_flags_byte(flags, mask, canonical_pairs)?;

        Ok(flags)
    }

    #[inline]
    pub fn validate_flags_byte(flags: u8, mask: u8, canonical_pairs: u8) -> Result<(), Error> {
        if (flags & !mask) != 0 || ((flags >> 1) & !flags & canonical_pairs) != 0 {
            Err(Self::create_error(ERR_INVALID_FLAGS))
        } else {
            Ok(())
        }
    }

    pub fn read_bool(&mut self) -> Result<bool, Error> {
        match self.read_byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Self::create_error(ERR_INVALID_BOOLEAN)),
        }
    }

    /// Reads `length` bit-packed booleans (`ceil(length / 8)` bytes, LSB-first).
    pub fn read_bool_bits(&mut self, length: usize) -> Result<Vec<bool>, Error> {
        let byte_len = length.div_ceil(8);
        let bytes = self.take(byte_len)?;
        let rem = length & 7;

        if rem != 0 && (bytes[byte_len - 1] >> rem) != 0 {
            return Err(Self::create_error(ERR_INVALID_BOOLEAN));
        }

        let mut items = Vec::with_capacity(length);
        let full = length >> 3;

        for &byte in &bytes[..full] {
            for bit in 0..8 {
                items.push((byte & (1 << bit)) != 0);
            }
        }

        if rem != 0 {
            let last = bytes[full];

            for bit in 0..rem {
                items.push((last & (1 << bit)) != 0);
            }
        }

        Ok(items)
    }

    /// Reads `length` 2-bit packed nullable booleans (`00`=null, `10`=false, `11`=true; `01` invalid).
    pub fn read_nullable_bool_bits(&mut self, length: usize) -> Result<Vec<Option<bool>>, Error> {
        let byte_len = length.div_ceil(4);
        let bytes = self.take(byte_len)?;
        let rem = length & 3;

        if rem != 0 && (bytes[byte_len - 1] >> (rem * 2)) != 0 {
            return Err(Self::create_error(ERR_INVALID_BOOLEAN));
        }

        for &byte in bytes {
            if ((byte & 0x55) & !(byte >> 1)) != 0 {
                return Err(Self::create_error(ERR_INVALID_BOOLEAN));
            }
        }

        let mut items = Vec::with_capacity(length);

        for index in 0..length {
            let code = (bytes[index >> 2] >> ((index & 3) * 2)) & 0b11;

            items.push(match code {
                0b00 => None,
                0b10 => Some(false),
                0b11 => Some(true),
                _ => unreachable!("0b01 rejected above"),
            });
        }

        Ok(items)
    }

    /// Reads `ceil(length / 8)` presence bitset bytes for `list<T?>` and validates trailing unused bits are 0.
    pub fn read_presence_bits(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let byte_len = length.div_ceil(8);
        let bytes = self.take(byte_len)?;
        let rem = length & 7;

        if rem != 0 && (bytes[byte_len - 1] >> rem) != 0 {
            return Err(Self::create_error(ERR_INVALID_FLAGS));
        }

        Ok(bytes)
    }

    pub(crate) fn read_fixed_items<T, const N: usize>(
        &mut self,
        length: usize,
        decode: impl Fn([u8; N]) -> T,
    ) -> Result<Vec<T>, Error> {
        let (chunks, _) = self.bytes[self.position..].as_chunks::<N>();

        // As with repeated read_array calls, skip any partial item.
        self.position += length.min(chunks.len()) * N;

        let items = chunks
            .get(..length)
            .ok_or_else(|| Self::create_error(ERR_UNEXPECTED_END))?;

        Ok(items.iter().copied().map(decode).collect())
    }

    #[inline]
    pub fn read_varuint(&mut self) -> Result<u64, Error> {
        let Some(&first) = self.bytes.get(self.position) else {
            return Err(Self::create_error(ERR_UNEXPECTED_END));
        };

        if first & CONTINUATION == 0 {
            self.position += 1;

            return Ok(u64::from(first));
        }

        if first < 0xc0 {
            let Some(&second) = self.bytes.get(self.position + 1) else {
                return Err(Self::create_error(ERR_UNEXPECTED_END));
            };
            let value = u64::from(first & 0x3f) | (u64::from(second) << 6);

            if value < 128 {
                return Err(Self::create_error(ERR_TOO_LARGE));
            }

            self.position += 2;

            return Ok(value);
        }

        self.read_long_varuint(first)
    }

    #[cold]
    #[inline(never)]
    fn read_long_varuint(&mut self, first: u8) -> Result<u64, Error> {
        let tail = first.leading_ones() as usize;
        let end = self.position + 1 + tail;

        if end > self.bytes.len() {
            return Err(Self::create_error(ERR_UNEXPECTED_END));
        }

        let tail_bytes = &self.bytes[self.position + 1..end];
        let value = Varuint::decode_tail(first, tail_bytes)
            .ok_or_else(|| Self::create_error(ERR_TOO_LARGE))?;

        self.position = end;

        Ok(value)
    }

    #[inline]
    pub fn read_varint(&mut self) -> Result<i64, Error> {
        Ok(self.read_varuint()?.unzigzag())
    }

    #[inline]
    pub fn read_length(&mut self) -> Result<usize, Error> {
        let length =
            u32::try_from(self.read_varuint()?).map_err(|_| Self::create_error(ERR_TOO_LARGE))?;

        usize::try_from(length).map_err(|_| Self::create_error(ERR_TOO_LARGE))
    }

    pub fn read_length_and_capacity(&mut self) -> Result<(usize, usize), Error> {
        let length = self.read_length()?;

        Ok((length, length.min(self.unread_len())))
    }

    pub fn read_str_with_len(&mut self, length: usize) -> Result<&'a str, Error> {
        let bytes = self.take(length)?;

        Self::decode_utf8(bytes)
    }

    pub fn read_str(&mut self) -> Result<&'a str, Error> {
        let length = self.read_length()?;

        self.read_str_with_len(length)
    }

    pub fn decode_utf8(bytes: &[u8]) -> Result<&str, Error> {
        simdutf8::compat::from_utf8(bytes).map_err(|_| Self::create_error(ERR_INVALID_UTF8))
    }

    pub fn with_string_layout<T>(
        &mut self,
        layout: &'static StringLayout,
        read: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.string_layout, layout);
        let result = read(self);

        self.string_layout = previous;

        result
    }

    pub fn read_utf16_le_with_units(&mut self, unit_count: usize) -> Result<String, Error> {
        const NON_ASCII_MASK: u64 = 0xFF80_FF80_FF80_FF80;

        let byte_len = unit_count
            .checked_mul(2)
            .ok_or_else(|| Self::create_error(ERR_TOO_LARGE))?;
        let bytes = self.take(byte_len)?;
        let (units, _) = bytes.as_chunks::<2>();

        let mut ascii = Vec::with_capacity(units.len());
        let mut consumed = 0;

        for chunk in bytes.as_chunks::<16>().0 {
            let first = u64::from_le_bytes(chunk[0..8].try_into().expect("8 bytes"));
            let second = u64::from_le_bytes(chunk[8..16].try_into().expect("8 bytes"));

            if (first | second) & NON_ASCII_MASK != 0 {
                break;
            }

            ascii.extend_from_slice(&[
                chunk[0], chunk[2], chunk[4], chunk[6], chunk[8], chunk[10], chunk[12], chunk[14],
            ]);
            consumed += 8;
        }

        while let Some(&[lo, hi]) = units.get(consumed) {
            if hi != 0 || lo >= 0x80 {
                break;
            }

            ascii.push(lo);
            consumed += 1;
        }

        let mut text = String::from_utf8(ascii).expect("ASCII bytes are valid UTF-8");

        if consumed < units.len() {
            text.reserve((units.len() - consumed) * 2);
            for scalar in
                char::decode_utf16(units[consumed..].iter().copied().map(u16::from_le_bytes))
            {
                text.push(scalar.map_err(|_| Error::Decode(DecodeFailure::InvalidUtf16Le))?);
            }
        }

        Ok(text)
    }

    pub fn read_utf16_le(&mut self) -> Result<String, Error> {
        let units = self.read_length()?;

        self.read_utf16_le_with_units(units)
    }

    pub fn read_string(&mut self) -> Result<String, Error> {
        if matches!(self.string_layout, StringLayout::Utf16Le) {
            return self.read_utf16_le();
        }

        self.read_str().map(str::to_owned)
    }

    pub fn read_char(&mut self) -> Result<char, Error> {
        let code = u32::try_from(self.read_varuint()?)
            .map_err(|_| Self::create_error(ERR_INVALID_CHAR))?;

        char::from_u32(code).ok_or_else(|| Self::create_error(ERR_INVALID_CHAR))
    }

    pub fn read_u8(&mut self) -> Result<u8, Error> {
        self.read_byte()
    }

    pub fn read_i8(&mut self) -> Result<i8, Error> {
        Ok(i8::from_le_bytes(self.read_array()?))
    }

    pub fn read_u16(&mut self) -> Result<u16, Error> {
        u16::try_from(self.read_varuint()?).map_err(|_| Self::create_error(ERR_TOO_LARGE))
    }

    #[inline]
    pub fn read_u32(&mut self) -> Result<u32, Error> {
        u32::try_from(self.read_varuint()?).map_err(|_| Self::create_error(ERR_TOO_LARGE))
    }

    #[inline]
    pub fn read_u64(&mut self) -> Result<u64, Error> {
        self.read_varuint()
    }

    pub fn read_i16(&mut self) -> Result<i16, Error> {
        i16::try_from(self.read_varint()?).map_err(|_| Self::create_error(ERR_TOO_LARGE))
    }

    pub fn read_i32(&mut self) -> Result<i32, Error> {
        i32::try_from(self.read_varint()?).map_err(|_| Self::create_error(ERR_TOO_LARGE))
    }

    #[inline]
    pub fn read_i64(&mut self) -> Result<i64, Error> {
        self.read_varint()
    }

    pub fn read_f32(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.read_array()?))
    }

    pub fn read_f64(&mut self) -> Result<f64, Error> {
        Ok(f64::from_le_bytes(self.read_array()?))
    }

    pub fn read_fixed16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.read_array()?))
    }

    pub fn read_fixed32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.read_array()?))
    }

    pub fn read_fixed64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.read_array()?))
    }

    pub fn read_bytes_with_len(&mut self, length: usize) -> Result<&'a [u8], Error> {
        self.take(length)
    }

    pub fn read_bytes(&mut self) -> Result<&'a [u8], Error> {
        let length = self.read_length()?;

        self.take(length)
    }

    fn create_error(failure: DecodeFailure) -> Error {
        Error::Decode(failure)
    }
}
