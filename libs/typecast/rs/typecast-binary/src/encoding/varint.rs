/// Bit set on every varuint byte but the last.
pub const CONTINUATION: u8 = 0x80;
pub const PAYLOAD: u8 = 0x7f;
pub(crate) const SHIFT: u32 = 7;

/// Least significant 7-bit group first.
#[derive(Debug, Clone, Copy)]
pub struct Varuint {
    bytes: [u8; Self::MAX_BYTES],
    size: u8,
}

impl Varuint {
    pub const MAX_BYTES: usize = 10;

    #[must_use]
    pub fn new(mut value: u64) -> Self {
        let mut bytes = [0; Self::MAX_BYTES];
        let mut size = 0;

        while value >= u64::from(CONTINUATION) {
            bytes[usize::from(size)] = (Self::to_low_byte(value) & PAYLOAD) | CONTINUATION;
            value >>= SHIFT;
            size += 1;
        }

        bytes[usize::from(size)] = Self::to_low_byte(value);

        Self {
            bytes,
            size: size + 1,
        }
    }

    #[must_use]
    pub fn measure(value: u64) -> usize {
        (u64::BITS - value.max(1).leading_zeros()).div_ceil(SHIFT) as usize
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.size)]
    }

    fn to_low_byte(value: u64) -> u8 {
        value.to_le_bytes()[0]
    }
}

pub(crate) trait ZigZag {
    fn zigzag(self) -> u64;
}

impl ZigZag for i64 {
    fn zigzag(self) -> u64 {
        ((self << 1) ^ (self >> 63)).cast_unsigned()
    }
}

pub(crate) trait UnZigZag {
    fn unzigzag(self) -> i64;
}

impl UnZigZag for u64 {
    fn unzigzag(self) -> i64 {
        (self >> 1).cast_signed() ^ -((self & 1).cast_signed())
    }
}

impl AsRef<[u8]> for Varuint {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}
