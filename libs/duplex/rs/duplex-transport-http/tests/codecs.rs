use duplex_transport_http::{Cursor, Events, RECEIVED_HEADER, Records, RequestHeaders};
use http::{HeaderMap, HeaderValue};

#[test]
fn should_preserve_full_precision_and_distinguish_zero_from_invalid_input() {
    for (text, expected) in [
        ("0", Some(0)),
        (" +9007199254740992 ", Some(1 << 53)),
        ("18446744073709551615", Some(u64::MAX)),
        ("18446744073709551616", None),
        ("-1", None),
        ("12x", None),
        ("", None),
    ] {
        let mut headers = HeaderMap::new();

        headers.insert(RECEIVED_HEADER, HeaderValue::from_str(text).unwrap());

        let parsed = RequestHeaders::parse(&headers);

        assert_eq!(parsed.last_batch, expected.unwrap_or(0));
        assert_eq!(parsed.has_acknowledgement, expected.is_some());
    }

    assert!(!RequestHeaders::parse(&HeaderMap::new()).has_acknowledgement);
}

#[test]
fn should_advance_only_over_contiguous_sequences() {
    let cursor = Cursor::default();

    for sequence in [0, 2, 1, 1, 3, 2, 2, 4] {
        cursor.advance(sequence);
    }

    assert_eq!(cursor.sequence(), 2);
}

#[test]
fn should_admit_exactly_the_space_left_after_both_varuint_prefixes() {
    let payload = vec![1; 16_400];

    for sequence in [1, 127, 128, 16_383, 16_384, u64::MAX] {
        for available in (0..145).chain(16_380..16_400) {
            let capacity = Records::batch_capacity(sequence, available);
            let mut output = Vec::new();

            if capacity > 0 {
                Records::append(&mut output, sequence, &payload[..capacity], available).unwrap();
                assert!(output.len() <= available);
                output.clear();
            }

            assert!(
                Records::append(&mut output, sequence, &payload[..=capacity], available).is_err()
            );
            assert_eq!(output, []);
        }
    }
}

#[test]
fn should_split_binary_records_at_every_byte() {
    let mut bytes = Vec::new();

    Records::append(&mut bytes, u64::MAX, &[42; 130], 150).unwrap();
    for end in 0..bytes.len() {
        let mut partial = &bytes[..end];

        assert!(Records::take(&mut partial, 150).unwrap().is_none());
        assert_eq!(partial.len(), end);
    }

    let mut input = bytes.as_slice();
    let record = Records::take(&mut input, 150).unwrap().unwrap();

    assert_eq!(Records::decode(record).unwrap(), (u64::MAX, &[42; 130][..]));
    assert_eq!(input, &[] as &[u8]);
    assert!(Records::take(&mut bytes.as_slice(), 138).is_err());
    assert!(Records::decode(&[0xff; 8]).is_err());
    assert!(Records::decode(&[0x80, 0x00]).is_err());
}

#[test]
fn should_decode_streamed_comments_and_events_across_every_boundary() {
    let mut output = String::new();

    Events::append(&mut output, u64::MAX, &[255, 254]);
    assert_eq!(output, "id: 18446744073709551615\ndata: //4=\n\n");

    let data = [Events::PREAMBLE, Events::HEARTBEAT, output.as_bytes()].concat();
    let mut events = Events::default();

    for (index, mut byte) in data.chunks(1).enumerate() {
        let record = events.read(&mut byte, 2).unwrap();

        assert_eq!(
            record,
            (index == data.len() - 1).then_some((u64::MAX, vec![255, 254]))
        );
    }

    assert!(events.is_complete());
    assert!(events.read(&mut &b"id: 1\ndata: ??\n\n"[..], 2).is_err());
}
