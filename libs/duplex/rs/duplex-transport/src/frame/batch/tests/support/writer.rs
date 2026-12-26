use typecast_binary::BinaryWriter;

use crate::definition::FrameKind;
use crate::frame::{BatchReader, FrameEncoder, FrameReader, SliceKey};

pub type RawFrame = (u8, Vec<u8>);

pub struct BatchFixture;

impl BatchFixture {
    pub fn read_slices(bytes: &[u8]) -> Vec<(SliceKey, Vec<RawFrame>)> {
        BatchReader::new(bytes)
            .expect("the batch to read")
            .map(|slice| {
                let slice = slice.expect("the slice to read");
                let mut frames = FrameReader::new(bytes, slice.frames);
                let mut read = Vec::new();

                while let Some(frame) = frames.read_raw().expect("the frames to read") {
                    read.push((frame.kind, bytes[frame.payload].to_vec()));
                }

                (slice.key, read)
            })
            .collect()
    }

    pub fn encode_frames(frames: &[(FrameKind, &[u8])]) -> (Vec<u8>, usize) {
        let mut writer = BinaryWriter::new();
        let mut encoder = FrameEncoder::new(&mut writer, BinaryWriter::NEWEST_MINOR);

        for (kind, payload) in frames {
            encoder
                .write_raw(kind.byte(), payload)
                .expect("the frame is written");
        }

        let last = encoder.last_frame_start().expect("a frame was written");

        (writer.into_bytes(), last)
    }
}
