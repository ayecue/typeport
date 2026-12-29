/// Bit set on every multi-byte prefix varuint's first byte (`>= 0x80`).
pub const CONTINUATION: u8 = 0x80;
pub const PAYLOAD: u8 = 0x7f;
pub(crate) const SHIFT: u32 = 7;

/// Minimum canonical value for each tail length `k = 0..=8` (total bytes `1 + k`).
pub const MIN_CANONICAL: [u64; 9] = [
    0,
    1 << 7,
    1 << 14,
    1 << 21,
    1 << 28,
    1 << 35,
    1 << 42,
    1 << 49,
    1 << 56,
];

/// Canonical MSB-unary prefix varuint with little-endian tail (`1..=9` bytes).
#[derive(Debug, Clone, Copy)]
pub struct Varuint {
    bytes: [u8; Self::MAX_BYTES],
    size: u8,
}

impl Varuint {
    pub const MAX_BYTES: usize = 9;

    #[must_use]
    pub fn new(value: u64) -> Self {
        let mut bytes = [0u8; Self::MAX_BYTES];

        if value < (1 << 7) {
            bytes[0] = value.to_le_bytes()[0];

            return Self { bytes, size: 1 };
        }

        if value < (1 << 14) {
            bytes[0] = 0x80 | (value.to_le_bytes()[0] & 0x3f);
            bytes[1] = (value >> 6).to_le_bytes()[0];

            return Self { bytes, size: 2 };
        }

        if value >= (1 << 56) {
            bytes[0] = 0xff;
            bytes[1..9].copy_from_slice(&value.to_le_bytes());

            return Self { bytes, size: 9 };
        }

        if value >= (1 << 49) {
            bytes[0] = 0xfe;
            bytes[1..8].copy_from_slice(&value.to_le_bytes()[..7]);

            return Self { bytes, size: 8 };
        }

        let size = Self::measure(value);
        let tail = size - 1; // 2..=6
        let payload_bits = 7 - tail; // 5..=1
        let prefix = !(0xffu8 >> tail);

        bytes[0] = prefix | (value.to_le_bytes()[0] & ((1u8 << payload_bits) - 1));

        let shifted = (value >> payload_bits).to_le_bytes();

        bytes[1..size].copy_from_slice(&shifted[..tail]);

        Self {
            bytes,
            size: u8::try_from(size).expect("prefix varint size fits in u8"),
        }
    }

    #[must_use]
    pub const fn measure(value: u64) -> usize {
        if value < (1 << 56) {
            let bits = u64::BITS - (if value == 0 { 1 } else { value }).leading_zeros();

            bits.div_ceil(SHIFT) as usize
        } else {
            9
        }
    }

    /// Decodes a prefix varuint from `bytes[..1 + tail]` where `tail = bytes[0].leading_ones()`.
    /// Returns `None` if the encoding is non-canonical (overlong).
    #[inline]
    #[must_use]
    pub fn decode_tail(first: u8, tail_bytes: &[u8]) -> Option<u64> {
        let tail = tail_bytes.len();
        let value = match tail {
            0 => u64::from(first),
            1 => u64::from(first & 0x3f) | (u64::from(tail_bytes[0]) << 6),
            2..=6 => {
                let payload_bits = 7 - tail;
                let low = u64::from(first & ((1u8 << payload_bits) - 1));
                let mut raw = [0u8; 8];

                raw[..tail].copy_from_slice(tail_bytes);

                low | (u64::from_le_bytes(raw) << payload_bits)
            }
            7 => {
                let mut raw = [0u8; 8];

                raw[..7].copy_from_slice(tail_bytes);

                u64::from_le_bytes(raw)
            }
            8 => {
                let mut raw = [0u8; 8];

                raw.copy_from_slice(tail_bytes);

                u64::from_le_bytes(raw)
            }
            _ => return None,
        };

        (value >= MIN_CANONICAL[tail]).then_some(value)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.size)]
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
