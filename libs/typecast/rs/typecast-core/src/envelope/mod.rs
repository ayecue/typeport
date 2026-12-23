pub(crate) mod error;

use crate::StreamError;

/// `start..end` are the record's bytes; the stream continues at `next`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordSpan {
    pub start: usize,
    pub end: usize,
    pub next: usize,
}

/// A header before each record and a footer after it, such as a binary record's length or a JSON record's newline.
pub trait Envelope {
    type Header: AsRef<[u8]>;

    const MAX_HEADER_BYTES: usize;
    /// The longest record a header can frame.
    const MAX_RECORD_BYTES: usize;
    const FOOTER: &'static [u8];

    fn create_header(length: usize) -> Self::Header;

    /// `None` while the record is incomplete.
    fn find_record(bytes: &[u8], max_length: usize) -> Result<Option<RecordSpan>, StreamError>;

    /// `previous_len` bytes at the start of `bytes` were already reported incomplete.
    /// Delimiter-based envelopes can skip that prefix; length headers still need it.
    fn resume_record(
        bytes: &[u8],
        max_length: usize,
        _previous_len: usize,
    ) -> Result<Option<RecordSpan>, StreamError> {
        Self::find_record(bytes, max_length)
    }

    /// The incomplete record's length with its envelope, when its header already encodes it.
    fn resolve_record_size(bytes: &[u8]) -> Option<usize>;
}
