use typecast_core::{Envelope, RecordSpan, StreamError};

/// Frames each JSON record with a newline footer, and no header; compact JSON contains no newline.
pub struct NewlineEnvelope;

impl Envelope for NewlineEnvelope {
    type Header = [u8; 0];

    const FOOTER: &'static [u8] = b"\n";
    const MAX_HEADER_BYTES: usize = 0;
    const MAX_RECORD_BYTES: usize = usize::MAX;

    fn create_header(_: usize) -> [u8; 0] {
        []
    }

    fn find_record(bytes: &[u8], max_length: usize) -> Result<Option<RecordSpan>, StreamError> {
        let window = &bytes[..bytes.len().min(max_length.saturating_add(1))];

        match window.iter().position(|&byte| byte == b'\n') {
            Some(end) => Ok(Some(RecordSpan {
                start: 0,
                end,
                next: end + 1,
            })),
            None if bytes.len() > max_length => Err(StreamError::RecordSize {
                length: bytes.len(),
                maximum: max_length,
            }),
            None => Ok(None),
        }
    }

    fn resolve_record_size(_: &[u8]) -> Option<usize> {
        None
    }
}
