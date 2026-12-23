use std::ops::Range;
use std::rc::Rc;

use typecast_core::{BorrowDecode, Codec};
use typedef_core::Validation;

use crate::codec::{InboundMessage, InboundNotification, PayloadCodec, ValueCodec};
use crate::definition::{Requirement, Violation};
use crate::error::Error;

#[derive(Debug, Clone)]
pub(crate) enum BodyBuffer {
    Batch(Rc<[u8]>),
    // Retain the assembler's allocation. Converting a Vec to Rc<[u8]> copies every byte.
    Chunk(Rc<Vec<u8>>),
}

impl BodyBuffer {
    pub(crate) fn as_slice(&self) -> &[u8] {
        match self {
            Self::Batch(bytes) => bytes,
            Self::Chunk(bytes) => bytes,
        }
    }
}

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

    pub(crate) fn decode_ref<C: Codec, N: InboundNotification<C>>(
        &self,
    ) -> Result<N::Ref<'_>, Error> {
        N::decode_ref(self.bytes(), self.minor, self.validates, self.validation)
    }

    pub(crate) fn decode_message<C: Codec, M: InboundMessage<C>>(&self) -> Result<M, Error> {
        M::decode_body(self.bytes(), self.minor, self.validates, self.validation)
    }

    pub(crate) fn decode_request_ref<'a, C: Codec, T: BorrowDecode<'a, C>>(
        &'a self,
    ) -> Result<T, Error> {
        C::decode_ref_with_validation(self.bytes(), self.minor, self.validates, self.validation)
    }
}
