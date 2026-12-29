use typecast_binary::BinaryReader;

use super::slice::Slice;
use super::{CORE_MAJOR, SliceKey};
use crate::codec::BatchHeaderCodec;
use crate::error::{DecodeFailure, Error};

const ERR_NO_SLICES: DecodeFailure = DecodeFailure::EmptyBatch;

pub struct BatchReader<'a> {
    reader: BinaryReader<'a>,
    core: u8,
    remaining_slices: u32,
}

impl<'a> BatchReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut reader = BinaryReader::new(bytes);
        let header = BatchHeaderCodec::decode(&mut reader)?;

        if header.slices == 0 {
            return Err(Error::Decode(ERR_NO_SLICES));
        }

        Ok(Self {
            reader,
            core: header.core,
            remaining_slices: header.slices,
        })
    }

    pub fn is_current_core(&self) -> bool {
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
