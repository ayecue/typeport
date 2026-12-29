use typecast_binary::{BinaryReader, BinaryWriter};

use super::{LAST_FRAME, SliceKey};
use crate::codec::BatchHeaderCodec;
use crate::definition::{BatchHeader, FrameKind};
use crate::error::Error;

const FRAGMENT_HEAD: usize = 2;

pub struct BatchWriter<'b> {
    batch: &'b mut BinaryWriter,
    remaining_slices: u32,
}

impl<'b> BatchWriter<'b> {
    pub fn new(batch: &'b mut BinaryWriter, core: u8, slices: u32) -> Result<Self, Error> {
        Self::with_reserved_header(batch, 0, core, slices)
    }

    pub(crate) fn with_reserved_header(
        batch: &'b mut BinaryWriter,
        reserved_header: usize,
        core: u8,
        slices: u32,
    ) -> Result<Self, Error> {
        batch.clear();
        batch.pad(reserved_header);
        BatchHeaderCodec::encode(&BatchHeader { core, slices }, batch)?;

        Ok(Self {
            batch,
            remaining_slices: slices,
        })
    }

    pub(crate) fn write_key(self, key: SliceKey) -> Result<(), Error> {
        key.write(self.batch)
    }

    pub(crate) fn measure_length_header(bytes: &[u8]) -> Result<usize, Error> {
        let mut length = BinaryReader::new(bytes);

        length.read_length()?;

        Ok(length.position())
    }

    pub fn write_slice(&mut self, key: SliceKey, frames: &[u8], last: usize) -> Result<(), Error> {
        self.remaining_slices -= 1;
        key.write(self.batch)?;

        let length_bytes = Self::measure_length_header(&frames[last + 1..])?;

        if self.remaining_slices > 0 {
            self.batch.write_length(frames.len() - length_bytes)?;
        }

        self.batch.write_raw(&frames[..last]);
        self.batch.write_byte(frames[last] | LAST_FRAME);
        self.batch.write_raw(&frames[last + 1 + length_bytes..]);

        Ok(())
    }

    pub(crate) fn write_fragment(
        &mut self,
        key: SliceKey,
        bytes: &[u8],
        ends: bool,
    ) -> Result<(), Error> {
        self.remaining_slices -= 1;
        key.write(self.batch)?;
        if self.remaining_slices > 0 {
            self.batch.write_length(FRAGMENT_HEAD + bytes.len())?;
        }

        self.batch
            .write_byte(FrameKind::Fragment.byte() | LAST_FRAME);
        self.batch.write_byte(u8::from(ends));
        self.batch.write_raw(bytes);

        Ok(())
    }

    pub fn write_raw_slice(&mut self, key: SliceKey, frames: &[u8]) -> Result<(), Error> {
        self.remaining_slices -= 1;
        key.write(self.batch)?;
        if self.remaining_slices > 0 {
            self.batch.write_length(frames.len())?;
        }

        self.batch.write_raw(frames);

        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/writer.rs"]
mod tests;
