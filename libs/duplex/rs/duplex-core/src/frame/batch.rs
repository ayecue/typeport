use std::ops::Range;

use typecast_binary::{BinaryReader, BinaryWriter};
use typecast_core::{Decode, Encode};

use super::SliceKey;
use crate::definition::{BatchHeader, CORE, FrameKind};
use crate::error::{DecodeFailure, Error};

pub(crate) const CORE_MAJOR: u8 = CORE.major.to_le_bytes()[0];
const _: () = assert!(
    CORE.major <= u8::MAX as u16,
    "a core's major fits in a byte"
);

pub(crate) const LAST_FRAME: u8 = 0x80;
const FRAGMENT_HEAD: usize = 2;
const ERR_NO_SLICES: DecodeFailure = DecodeFailure::EmptyBatch;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slice {
    pub(crate) key: SliceKey,
    pub(crate) frames: Range<usize>,
}

pub(crate) struct BatchReader<'a> {
    reader: BinaryReader<'a>,
    core: u8,
    remaining_slices: u32,
}

impl<'a> BatchReader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut reader = BinaryReader::new(bytes);
        let header = BatchHeader::decode(&mut reader)?;

        if header.slices == 0 {
            return Err(Error::Decode(ERR_NO_SLICES));
        }

        Ok(Self {
            reader,
            core: header.core,
            remaining_slices: header.slices,
        })
    }

    pub(crate) fn is_current_core(&self) -> bool {
        self.core == CORE_MAJOR
    }

    pub(crate) fn core(&self) -> u8 {
        self.core
    }

    fn read_slice(&mut self) -> Result<Slice, Error> {
        self.remaining_slices -= 1;

        let key = SliceKey::read(&mut self.reader)?;
        let length = if self.remaining_slices == 0 {
            self.reader.unread_len()
        } else {
            self.reader.read_length()?
        };
        let start = self.reader.position();

        self.reader.take(length)?;

        Ok(Slice {
            key,
            frames: start..start + length,
        })
    }
}

impl Iterator for BatchReader<'_> {
    type Item = Result<Slice, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining_slices == 0 {
            return None;
        }

        let slice = self.read_slice();

        if slice.is_err() {
            self.remaining_slices = 0;
        }

        Some(slice)
    }
}

pub(crate) struct BatchWriter<'b> {
    batch: &'b mut BinaryWriter,
    remaining_slices: u32,
}

impl<'b> BatchWriter<'b> {
    pub(crate) fn new(batch: &'b mut BinaryWriter, core: u8, slices: u32) -> Result<Self, Error> {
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
        BatchHeader { core, slices }.encode(batch)?;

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

    pub(crate) fn write_slice(
        &mut self,
        key: SliceKey,
        frames: &[u8],
        last: usize,
    ) -> Result<(), Error> {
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

    pub(crate) fn write_last_slice(&mut self, key: SliceKey, frames: &[u8]) -> Result<(), Error> {
        self.remaining_slices -= 1;
        key.write(self.batch)?;
        self.batch.write_raw(frames);

        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/batch.rs"]
mod tests;
