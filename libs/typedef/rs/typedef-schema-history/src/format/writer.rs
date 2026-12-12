#[derive(Default)]
pub(crate) struct HistoryWriter {
    bytes: Vec<u8>,
}

impl HistoryWriter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub(crate) fn write_u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub(crate) fn write_u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn write_f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn write_varuint(&mut self, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;

            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }

            self.write_u8(byte);
            if value == 0 {
                break;
            }
        }
    }

    pub(crate) fn write_u16(&mut self, value: u16) {
        self.write_varuint(u64::from(value));
    }

    pub(crate) fn write_count(&mut self, value: usize) {
        self.write_varuint(value as u64);
    }

    pub(crate) fn write_zigzag(&mut self, value: i64) {
        self.write_varuint((value.cast_unsigned() << 1) ^ (value >> 63).cast_unsigned());
    }

    pub(crate) fn write_text(&mut self, value: &str) {
        self.write_count(value.len());
        self.bytes.extend_from_slice(value.as_bytes());
    }

    pub(crate) fn write_bytes(&mut self, value: &[u8]) {
        self.bytes.extend_from_slice(value);
    }
}
