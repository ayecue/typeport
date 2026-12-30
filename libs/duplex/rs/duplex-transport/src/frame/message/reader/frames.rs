use std::ops::Range;

use typecast_binary::{BinaryReader, CONTINUATION};

use super::raw::RawFrame;
use crate::definition::FrameKind;
use crate::error::Error;
use crate::frame::{CORE_MAJOR, Frame, LAST_FRAME};

pub(in crate::frame::message) const KIND: u8 = !LAST_FRAME;

pub struct FrameReader<'a> {
    batch: &'a [u8],
    position: usize,
    end: usize,
    last_length: usize,
    core: u8,
}

impl<'a> FrameReader<'a> {
    pub fn new(batch: &'a [u8], frames: Range<usize>) -> Self {
        Self {
            batch,
            position: frames.start,
            end: frames.end,
            last_length: 0,
            core: CORE_MAJOR,
        }
    }

    /// The core major in the batch header selects the layout of `Open`.
    #[must_use]
    pub fn with_core(mut self, core: u8) -> Self {
        self.core = core;

        self
    }

    pub fn read_raw(&mut self) -> Result<Option<RawFrame>, Error> {
        if self.position >= self.end {
            return Ok(None);
        }

        let kind = self.batch[self.position];

        if kind & LAST_FRAME == 0
            && let Some(&length) = self.batch.get(self.position + 1)
            && length & CONTINUATION == 0
        {
            let start = self.position + 2;
            let end = start + usize::from(length);

            if end <= self.end {
                self.last_length = end - self.position;
                self.position = end;

                return Ok(Some(RawFrame {
                    kind: kind & KIND,
                    payload: start..end,
                }));
            }
        }

        let mut reader = BinaryReader::new(&self.batch[self.position..self.end]);
        let kind = reader.read_byte()?;
        let length = if kind & LAST_FRAME == 0 {
            reader.read_length()?
        } else {
            reader.unread_len()
        };
        let start = self.position + reader.position();

        reader.take(length)?;
        self.last_length = start + length - self.position;
        self.position = start + length;

        Ok(Some(RawFrame {
            kind: kind & KIND,
            payload: start..start + length,
        }))
    }

    pub fn last_length(&self) -> usize {
        self.last_length
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, Error> {
        while let Some(raw) = self.read_raw()? {
            if let Ok(kind) = FrameKind::try_from(u32::from(raw.kind)) {
                let payload = &self.batch[raw.payload.clone()];

                return Frame::read(
                    self.core,
                    kind,
                    &mut BinaryReader::new(payload),
                    raw.payload.start,
                )
                .map(Some);
            }
        }

        Ok(None)
    }
}

impl Iterator for FrameReader<'_> {
    type Item = Result<Frame, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.read_frame().transpose();

        if matches!(frame, Some(Err(_))) {
            self.position = self.end;
        }

        frame
    }
}
