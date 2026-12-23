use std::borrow::Cow;

use typecast_binary::{BinaryReader, DecodeFailure, Error};
use typecast_core::{BorrowDecode, Decode};

use crate::support::strings::{TextSample, TextSampleRef, TextValue, TextValueRef};
use crate::support::values::{decode, encode};

#[test]
fn should_select_the_encoding_of_each_string_independently() {
    let sample = TextSample {
        title: "é".into(),
        body: "\u{feff}🙂".into(),
        labels: [("東".into(), vec!["é".into()])].into(),
        lines: vec![None, Some("A".into())],
        suffix: "Z".into(),
    };
    let bytes = [
        2, 0xc3, 0xa9, 6, 0xff, 0xfe, 0x3d, 0xd8, 0x42, 0xde, 1, 2, 0x71, 0x67, 1, 2, 0xc3, 0xa9,
        2, 0, 1, 2, 65, 0, 1, 90,
    ];
    assert_eq!(encode(&sample), bytes);
    assert_eq!(decode::<TextSample>(&bytes).unwrap(), sample);
    let view =
        TextSampleRef::decode_ref(&mut BinaryReader::new(&bytes).with_validation(true)).unwrap();
    assert!(matches!(view.body, Cow::Owned(_)));
    assert_eq!(view.title.as_ptr(), bytes[1..].as_ptr());
    assert_eq!(view.into_owned(), sample);
    for variant in [
        TextValue::Utf16Le("🙂".into()),
        TextValue::Utf8("🙂".into()),
    ] {
        let data = encode(&variant);
        let view = TextValueRef::decode_ref(&mut BinaryReader::new(&data)).unwrap();
        assert_eq!(view.into_owned(), variant);
    }
}

#[test]
fn should_validate_utf8_length_and_pattern_after_transcoding() {
    for (body, valid) in [("12345678", true), ("東東東", false), ("\n", false)] {
        let mut writer = typecast_binary::BinaryWriter::new();
        writer.write_string("").unwrap();
        writer.write_utf16_le(body).unwrap();
        writer.write_raw(&[0, 0, 0]);
        let mut reader = BinaryReader::new(writer.as_slice()).with_validation(true);
        let result = TextSample::decode(&mut reader);
        assert_eq!(result.is_ok(), valid);
        if !valid {
            assert!(matches!(result, Err(Error::Invalid(_))));
        }
    }
}

#[test]
fn should_reject_malformed_utf16_even_without_validation() {
    for bytes in [
        &[1, 0][..],
        &[2, 0, 0xd8],
        &[2, 0, 0xdc],
        &[4, 0, 0xd8, 65, 0],
    ] {
        assert_eq!(
            BinaryReader::new(bytes).read_utf16_le(),
            Err(Error::Decode(DecodeFailure::InvalidUtf16Le))
        );
    }
    assert_eq!(
        BinaryReader::new(&[2, 0]).read_utf16_le(),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );
}
