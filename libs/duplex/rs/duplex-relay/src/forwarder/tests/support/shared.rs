use std::ops::Range;
use std::rc::Rc;

use duplex_core::ConnectionId;
use duplex_transport::endpoint::Inbound;
use duplex_transport::frame::{Control, FrameEncoder};
use typecast_binary::BinaryWriter;

pub struct FrameBuffer {
    pub bytes: Rc<[u8]>,
    pub range: Range<usize>,
}

impl FrameBuffer {
    pub fn from_controls(controls: &[Control]) -> Self {
        let mut writer = BinaryWriter::default();
        let mut encoder = FrameEncoder::new(&mut writer, BinaryWriter::NEWEST_MINOR);

        for control in controls {
            encoder.write_control(control).expect("control encodes");
        }

        let range = 0..writer.as_slice().len();
        let bytes: Rc<[u8]> = Rc::from(writer.into_bytes());

        Self { bytes, range }
    }

    pub fn from_raw_frames(kind: u8, payload: &[u8]) -> Self {
        let mut writer = BinaryWriter::default();
        let mut encoder = FrameEncoder::new(&mut writer, BinaryWriter::NEWEST_MINOR);

        encoder.write_raw(kind, payload).expect("raw frame encodes");

        let range = 0..writer.as_slice().len();
        let bytes: Rc<[u8]> = Rc::from(writer.into_bytes());

        Self { bytes, range }
    }

    pub fn from_padded(bytes: &[u8]) -> Self {
        let mut buffer = vec![0xaa, 0xbb];

        buffer.extend_from_slice(bytes);

        let end = buffer.len();

        buffer.push(0xcc);

        Self {
            bytes: Rc::from(buffer),
            range: 2..end,
        }
    }

    pub fn ack_control(connection: ConnectionId) -> Control {
        Control::Ack {
            id: 5,
            connection,
            core: duplex_core::Version { major: 1, minor: 0 },
            protocol: duplex_core::Version { major: 1, minor: 2 },
            fingerprint: 1234,
            deprecation: None,
            payload: vec![7, 8, 9],
        }
    }

    pub fn inbound(&self, connection: Option<ConnectionId>, core: u8) -> Inbound<'_> {
        Inbound {
            batch: &self.bytes,
            frames: self.range.clone(),
            connection,
            core,
        }
    }

    pub fn frame_bytes(&self) -> &[u8] {
        &self.bytes[self.range.clone()]
    }
}
