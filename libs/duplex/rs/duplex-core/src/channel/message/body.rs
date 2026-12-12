use std::ops::Range;
use std::rc::Rc;

use typecast_core::Codec;
use typedef_core::Validation;

use crate::codec::{InboundMessage, InboundNotification, ValueCodec};
use crate::definition::{Requirement, Violation};
use crate::error::Error;

#[derive(Debug, Clone)]
pub(crate) struct Body {
    batch: Rc<[u8]>,
    start: u32,
    end: u32,
    minor: u16,
    validates: bool,
    validation: &'static Validation,
}

impl Body {
    pub(crate) fn from_chunk(bytes: Vec<u8>) -> Self {
        let length = bytes.len();

        Self::new(bytes.into(), 0..length, typecast_core::NEWEST_MINOR)
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.batch[self.start as usize..self.end as usize]
    }

    pub(crate) fn minor(&self) -> u16 {
        self.minor
    }

    pub(crate) fn new(batch: Rc<[u8]>, range: Range<usize>, minor: u16) -> Self {
        Self {
            batch,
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
        if self.end - self.start > limit {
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
}
