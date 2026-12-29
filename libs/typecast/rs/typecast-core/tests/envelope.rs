use typecast_core::{Envelope, RecordSpan, StreamError};

use crate::support::envelope::LineEnvelope;

#[test]
fn should_format_stream_errors_with_their_lengths_and_maximums() {
    assert_eq!(
        StreamError::RecordSize {
            length: 4097,
            maximum: 4096,
        }
        .to_string(),
        "a record of 4097 bytes is longer than 4096"
    );
    assert_eq!(
        StreamError::HeaderSize { maximum: 4 }.to_string(),
        "a record header exceeds 4 bytes"
    );
    assert_eq!(
        StreamError::Incomplete.to_string(),
        "the input ends inside a record"
    );
}

#[test]
fn should_include_the_previous_prefix_when_resuming_a_record() {
    assert_eq!(LineEnvelope::resume_record(b"abcd", 5, 2), Ok(None));
    assert_eq!(
        LineEnvelope::resume_record(b"abcde\nnext", 5, 4),
        Ok(Some(RecordSpan {
            start: 0,
            end: 5,
            next: 6,
        }))
    );
}

#[test]
fn should_propagate_the_record_limit_error_when_resuming() {
    assert_eq!(
        LineEnvelope::resume_record(b"abcde\n", 4, 3),
        Err(StreamError::RecordSize {
            length: 5,
            maximum: 4,
        })
    );
}
