use super::{AliasTable, Frame, Key};

pub const CORE: u8 = 1;
pub(super) const CONTINUATION: u8 = 0x80;
pub(super) const LAST_FRAME: u8 = 0x80;
pub(super) const PAYLOAD_MASK: u8 = 0x7f;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice {
    pub core: u8,
    pub channel: u32,
    pub sender: u8,
    pub connection: u32,
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

impl Version {
    pub(super) fn encode(self, bytes: &mut Vec<u8>) {
        Slice::write_varuint(bytes, u64::from(self.major));
        Slice::write_varuint(bytes, u64::from(self.minor));
    }
}

impl Slice {
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Self {
        let mut slices = AliasTable::default().read(bytes);

        assert_eq!(slices.len(), 1, "a batch of one slice");

        slices.remove(0)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        Self::encode_slices(self.core, &[(Key::Route, self.clone())])
    }

    #[must_use]
    pub fn encode_slices(core: u8, slices: &[(Key, Self)]) -> Vec<u8> {
        let mut bytes = vec![core];

        Self::write_varuint(&mut bytes, slices.len() as u64);
        for (index, (key, slice)) in slices.iter().enumerate() {
            match *key {
                Key::Route => {
                    bytes.push(0);
                    slice.encode_route(&mut bytes);
                }
                Key::Announcement(alias) => {
                    Self::write_varuint(&mut bytes, u64::from(alias * 2 - 1));
                    slice.encode_route(&mut bytes);
                }
                Key::Alias(alias) => Self::write_varuint(&mut bytes, u64::from(alias * 2)),
            }

            let frames = slice.encode_frames();

            if index + 1 < slices.len() {
                Self::write_varuint(&mut bytes, frames.len() as u64);
            }

            bytes.extend_from_slice(&frames);
        }

        bytes
    }

    fn encode_route(&self, bytes: &mut Vec<u8>) {
        bytes.push(self.sender);
        bytes.extend_from_slice(&self.channel.to_le_bytes());
        bytes.extend_from_slice(&self.connection.to_le_bytes());
    }

    fn encode_frames(&self) -> Vec<u8> {
        let mut bytes = Vec::new();

        for (index, frame) in self.frames.iter().enumerate() {
            let (kind, payload) = frame.encode();

            if index + 1 == self.frames.len() {
                bytes.push(kind | LAST_FRAME);
            } else {
                bytes.push(kind);
                Self::write_varuint(&mut bytes, payload.len() as u64);
            }

            bytes.extend_from_slice(&payload);
        }

        bytes
    }

    pub fn write_varuint(bytes: &mut Vec<u8>, mut value: u64) {
        while value >= u64::from(CONTINUATION) {
            bytes.push((value.to_le_bytes()[0] & PAYLOAD_MASK) | CONTINUATION);
            value >>= 7;
        }

        bytes.push(value.to_le_bytes()[0]);
    }
}
