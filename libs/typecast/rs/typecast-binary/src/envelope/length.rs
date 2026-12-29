use typecast_core::{Envelope, RecordSpan, StreamError};

use crate::Varuint;

const SHIFT: usize = 7;

/// Frames each binary record with a header of its length as a prefix varuint, and no footer.
pub struct LengthEnvelope;

impl LengthEnvelope {
    fn read_length(bytes: &[u8]) -> Result<Option<(usize, usize)>, StreamError> {
        let Some(&first) = bytes.first() else {
            return Ok(None);
        };
        let tail = first.leading_ones() as usize;
        let header_len = 1 + tail;

        if header_len > Self::MAX_HEADER_BYTES {
            return Err(StreamError::HeaderSize {
                maximum: Self::MAX_HEADER_BYTES,
            });
        }

        if bytes.len() < header_len {
            return Ok(None);
        }

        let Some(length) = Varuint::decode_tail(first, &bytes[1..header_len]) else {
            return Err(StreamError::HeaderSize {
                maximum: Self::MAX_HEADER_BYTES,
            });
        };

        let length = usize::try_from(length).map_err(|_| StreamError::HeaderSize {
            maximum: Self::MAX_HEADER_BYTES,
        })?;

        Ok(Some((length, header_len)))
    }
}

impl Envelope for LengthEnvelope {
    type Header = Varuint;

    const FOOTER: &'static [u8] = &[];
    const MAX_HEADER_BYTES: usize = 4;
    const MAX_RECORD_BYTES: usize = (1 << (SHIFT * Self::MAX_HEADER_BYTES)) - 1;

    fn create_header(length: usize) -> Varuint {
        Varuint::new(length as u64)
    }

    fn find_record(bytes: &[u8], max_length: usize) -> Result<Option<RecordSpan>, StreamError> {
        let Some((length, start)) = Self::read_length(bytes)? else {
            return Ok(None);
        };

        if length > max_length {
            return Err(StreamError::RecordSize {
                length,
                maximum: max_length,
            });
        }

        let end = start + length;

        Ok((end <= bytes.len()).then_some(RecordSpan {
            start,
            end,
            next: end,
        }))
    }

    fn resolve_record_size(bytes: &[u8]) -> Option<usize> {
        Self::read_length(bytes)
            .ok()
            .flatten()
            .map(|(length, header)| header + length)
    }
}
