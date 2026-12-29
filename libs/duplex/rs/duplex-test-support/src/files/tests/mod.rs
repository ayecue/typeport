use std::panic;

use crate::binary::{BinaryCodec, Hex};

#[test]
fn should_format_and_parse_hex_at_boundaries_and_reject_invalid_text() {
    assert_eq!(Hex::format(&[]), "");
    assert_eq!(Hex::format(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    assert_eq!(Hex::parse(""), Vec::<u8>::new());
    assert_eq!(Hex::parse("AB"), vec![0xab]);
    assert_eq!(Hex::parse("000fa5ff"), vec![0x00, 0x0f, 0xa5, 0xff]);

    for value in [0_u8, 1, 15, 16, 127, 128, 254, 255] {
        let encoded = Hex::format(&[value]);

        assert_eq!(encoded.len(), 2);
        assert_eq!(Hex::parse(&encoded), vec![value]);
    }

    assert!(panic::catch_unwind(|| Hex::parse("f")).is_err());
    assert!(panic::catch_unwind(|| Hex::parse("zz")).is_err());
}

#[test]
fn should_decode_binary_values_only_without_trailing_or_missing_bytes() {
    let value = 0x0102_0304_u32;
    let encoded = BinaryCodec::encode_bytes(&value);

    assert_eq!(BinaryCodec::decode::<u32>(&encoded), Ok(value));
    assert_eq!(
        BinaryCodec::decode::<u32>(&BinaryCodec::encode_bytes_at_minor(&value, 0)),
        Ok(value)
    );

    let mut with_trailing = encoded.clone();

    with_trailing.push(0);
    assert!(BinaryCodec::decode::<u32>(&with_trailing).is_err());
    assert!(BinaryCodec::decode::<u32>(&encoded[..encoded.len() - 1]).is_err());
    assert!(BinaryCodec::decode::<u32>(&[]).is_err());
}
