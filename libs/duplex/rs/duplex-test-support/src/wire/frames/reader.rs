use super::Version;
use super::slice::{CONTINUATION, PAYLOAD_MASK};

const ROUTE_BYTES: usize = 9;

pub(super) struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) position: usize,
}

impl Reader<'_> {
    pub(super) fn read_byte(&mut self) -> u8 {
        let byte = self.bytes[self.position];

        self.position += 1;

        byte
    }

    pub(super) fn read_varuint(&mut self) -> u64 {
        let mut value = 0;
        let mut shift = 0;

        loop {
            let byte = self.read_byte();

            value |= u64::from(byte & PAYLOAD_MASK) << shift;
            if byte & CONTINUATION == 0 {
                return value;
            }

            shift += 7;
        }
    }

    pub(super) fn read_varuint_u32(&mut self) -> u32 {
        u32::try_from(self.read_varuint()).expect("the varuint fits 32 bits")
    }

    pub(super) fn read_varuint_u16(&mut self) -> u16 {
        u16::try_from(self.read_varuint()).expect("the varuint fits 16 bits")
    }

    pub(super) fn read_varuint_length(&mut self) -> usize {
        usize::try_from(self.read_varuint()).expect("the length fits the address space")
    }

    pub(super) fn read_fixed32(&mut self) -> u32 {
        let bytes = self.bytes[self.position..self.position + 4]
            .try_into()
            .expect("four bytes");

        self.position += 4;

        u32::from_le_bytes(bytes)
    }

    pub(super) fn read_route(&mut self) -> (u8, u32, u32) {
        let start = self.position;
        let sender = self.read_byte();
        let channel = self.read_fixed32();
        let connection = self.read_fixed32();

        debug_assert_eq!(self.position - start, ROUTE_BYTES);

        (sender, channel, connection)
    }

    pub(super) fn read_version(&mut self) -> Version {
        Version {
            major: self.read_varuint_u16(),
            minor: self.read_varuint_u16(),
        }
    }

    pub(super) fn read_text(&mut self) -> String {
        let length = self.read_varuint_length();
        let text = &self.bytes[self.position..self.position + length];

        self.position += length;

        String::from_utf8(text.to_vec()).expect("UTF-8")
    }

    pub(super) fn read_tail(&mut self) -> &[u8] {
        let tail = &self.bytes[self.position..];

        self.position = self.bytes.len();

        tail
    }
}
