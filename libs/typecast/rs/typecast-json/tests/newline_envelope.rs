use typecast_core::{Envelope, RecordSpan, StreamError};
use typecast_json::NewlineEnvelope;

#[test]
fn should_find_the_record_before_a_newline() {
    assert_eq!(
        NewlineEnvelope::find_record(b"{\"a\":1}\n{", 64),
        Ok(Some(RecordSpan {
            start: 0,
            end: 7,
            next: 8,
        }))
    );
    assert_eq!(NewlineEnvelope::find_record(b"{\"a\":", 64), Ok(None));
}

#[test]
fn should_refuse_a_record_longer_than_the_limit() {
    assert_eq!(
        NewlineEnvelope::find_record(b"12345", 4),
        Err(StreamError::RecordSize {
            length: 5,
            maximum: 4,
        })
    );
    assert_eq!(
        NewlineEnvelope::find_record(b"1234\n", 4).map(|span| span.map(|span| span.end)),
        Ok(Some(4))
    );
}
