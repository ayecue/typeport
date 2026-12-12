use std::path::{Path, PathBuf};

use crate::HistoryError;

pub(crate) struct HistoryReader<'a> {
    file: PathBuf,
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> HistoryReader<'a> {
    pub(crate) fn new(file: &Path, bytes: &'a [u8]) -> Self {
        Self {
            file: file.to_owned(),
            bytes,
            offset: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }

    pub(crate) fn unread_len(&self) -> usize {
        self.bytes.len() - self.offset
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8, HistoryError> {
        let Some(value) = self.bytes.get(self.offset).copied() else {
            return Err(self.error("the file ends here"));
        };

        self.offset += 1;

        Ok(value)
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, HistoryError> {
        Ok(u32::from_le_bytes(self.read_array()?))
    }

    pub(crate) fn read_f64(&mut self) -> Result<f64, HistoryError> {
        Ok(f64::from_le_bytes(self.read_array()?))
    }

    pub(crate) fn read_varuint(&mut self) -> Result<u64, HistoryError> {
        let mut value = 0_u64;

        for index in 0..10 {
            let byte = self.read_u8()?;
            let payload = byte & 0x7f;

            if index == 9 && payload > 1 {
                return Err(self.error("a varuint exceeds 64 bits"));
            }

            value |= u64::from(payload) << (index * 7);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }

        Err(self.error("a varuint exceeds ten bytes"))
    }

    pub(crate) fn read_u16(&mut self) -> Result<u16, HistoryError> {
        self.read_varuint()?
            .try_into()
            .map_err(|_| self.error("a number exceeds u16"))
    }

    pub(crate) fn read_count(&mut self) -> Result<usize, HistoryError> {
        self.read_varuint()?
            .try_into()
            .map_err(|_| self.error("a count exceeds the platform's address space"))
    }

    pub(crate) fn read_zigzag(&mut self) -> Result<i64, HistoryError> {
        let value = self.read_varuint()?;

        Ok((value >> 1).cast_signed() ^ -(value & 1).cast_signed())
    }

    pub(crate) fn read_text(&mut self) -> Result<String, HistoryError> {
        let length = self.read_count()?;
        let bytes = self.read_slice(length)?;

        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|error| self.error(&format!("text is not UTF-8: {error}")))
    }

    pub(crate) fn read_slice(&mut self, length: usize) -> Result<&'a [u8], HistoryError> {
        let end = self
            .offset
            .checked_add(length)
            .ok_or_else(|| self.error("a byte range overflows"))?;
        let Some(bytes) = self.bytes.get(self.offset..end) else {
            return Err(self.error("the file ends inside a value"));
        };

        self.offset = end;

        Ok(bytes)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], HistoryError> {
        let bytes: [u8; N] = self
            .read_slice(N)?
            .try_into()
            .expect("a slice of the requested length");

        Ok(bytes)
    }

    pub(crate) fn error(&self, reason: &str) -> HistoryError {
        HistoryError::File {
            file: self.file.clone(),
            reason: format!("at byte {}: {reason}", self.offset),
        }
    }
}
