use std::ops::Range;
use std::rc::Rc;

use duplex_core::definition::{Requirement, Violation};
use duplex_transport::Error;
use typedef_core::Validation;

use super::BodyBuffer;
use crate::codec::ValueCodec;

#[derive(Debug, Clone)]
pub(crate) struct Body {
    buffer: BodyBuffer,
    start: u32,
    end: u32,
    minor: u16,
    validates: bool,
    validation: &'static Validation,
}

impl Body {
    pub(crate) fn from_chunk(bytes: Vec<u8>) -> Self {
        let length = bytes.len();

        Self::new(
            BodyBuffer::Chunk(Rc::new(bytes)),
            0..length,
            typecast_core::NEWEST_MINOR,
        )
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.buffer.as_slice()[self.start as usize..self.end as usize]
    }

    pub(crate) fn len(&self) -> u32 {
        self.end - self.start
    }

    pub(crate) fn minor(&self) -> u16 {
        self.minor
    }

    pub(crate) fn validates(&self) -> bool {
        self.validates
    }

    pub(crate) fn validation(&self) -> &'static Validation {
        self.validation
    }

    pub(crate) fn new(buffer: BodyBuffer, range: Range<usize>, minor: u16) -> Self {
        Self {
            buffer,
            start: u32::try_from(range.start).unwrap_or(u32::MAX),
            end: u32::try_from(range.end).unwrap_or(u32::MAX),
            minor,
            validates: false,
            validation: &Validation::Any,
        }
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Self {
        let base = self.start as usize;

        Self {
            buffer: self.buffer.clone(),
            start: u32::try_from(base + range.start).unwrap_or(u32::MAX),
            end: u32::try_from(base + range.end).unwrap_or(u32::MAX),
            minor: self.minor,
            validates: false,
            validation: &Validation::Any,
        }
    }

    pub(crate) fn validate(
        &mut self,
        validation: &'static Validation,
        limit: u32,
    ) -> Result<(), Error> {
        if self.len() > limit {
            return Err(Error::Invalid(Violation {
                path: Vec::new(),
                requirement: Requirement::Limit,
            }));
        }

        self.validates = true;
        self.validation = validation;

        Ok(())
    }

    pub(crate) fn decode<T>(&self, codec: ValueCodec<T>) -> Result<T, Error> {
        codec.decode(self.bytes(), self.minor, self.validates, self.validation)
    }
}
