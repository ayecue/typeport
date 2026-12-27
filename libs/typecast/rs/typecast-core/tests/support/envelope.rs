use typecast_core::{Envelope, RecordSpan, StreamError};

pub struct LineEnvelope;

impl Envelope for LineEnvelope {
    type Header = [u8; 0];

    const FOOTER: &'static [u8] = b"\n";
    const MAX_HEADER_BYTES: usize = 0;
    const MAX_RECORD_BYTES: usize = 1024;

    fn create_header(_length: usize) -> Self::Header {
        []
    }

    fn find_record(bytes: &[u8], max_length: usize) -> Result<Option<RecordSpan>, StreamError> {
        let delimiter = bytes.iter().position(|byte| *byte == b'\n');
        let length = delimiter.unwrap_or(bytes.len());

        if length > max_length {
            return Err(StreamError::RecordSize {
                length,
                maximum: max_length,
            });
        }

        Ok(delimiter.map(|end| RecordSpan {
            start: 0,
            end,
            next: end + 1,
        }))
    }

    fn resolve_record_size(_bytes: &[u8]) -> Option<usize> {
        None
    }
}
