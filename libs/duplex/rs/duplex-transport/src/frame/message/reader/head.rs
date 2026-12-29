use typecast_binary::BinaryReader;

use super::super::MessageKey;
use super::frames::KIND;
use crate::definition::FrameKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHead {
    pub kind: FrameKind,
    pub length: Option<usize>,
    pub id: Option<u32>,
}

impl FrameHead {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut reader = BinaryReader::new(bytes);
        let kind = FrameKind::try_from(u32::from(reader.read_byte().ok()? & KIND)).ok()?;
        let length = reader.read_length().ok()?;
        // On 32-bit targets a valid frame length can exceed the largest Vec.
        // Still read the exchange ID so the peer receives the rejection.
        let length = reader
            .position()
            .checked_add(length)
            .filter(|&bytes| isize::try_from(bytes).is_ok());
        let id = match kind {
            FrameKind::Message => reader
                .read_u32()
                .ok()
                .map(MessageKey::from_u32)
                .filter(|key| key.has_id)
                .and_then(|_| reader.read_u32().ok()),
            FrameKind::ResponseEnd
            | FrameKind::Failure
            | FrameKind::Cancel
            | FrameKind::ResponseStart
            | FrameKind::ResponseItem
            | FrameKind::ResponseItems
            | FrameKind::ResponseCredit
            | FrameKind::MessageItem
            | FrameKind::MessageItems
            | FrameKind::MessageEnd
            | FrameKind::MessageCredit => reader.read_u32().ok(),
            _ => None,
        };

        Some(Self { kind, length, id })
    }
}
