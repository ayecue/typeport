use std::path::Path;
use std::{env, fs};

use typecast_binary::{Binary, DecodeFailure, Error};
use typecast_core::Codec;
use typecast_json::Json;

#[test]
fn should_preserve_an_integer_beyond_javascript_number_precision() {
    let json = br#""-9007199254740993""#;
    let value = Json::from_bytes::<i64>(json).unwrap();

    assert_eq!(value, -9_007_199_254_740_993);

    let bytes = Binary::to_bytes(&value).unwrap();

    assert_eq!(bytes, [0x81, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x20]);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        fs::write(Path::new(&folder).join("integer.bin"), bytes).unwrap();
    }
}

#[test]
fn should_reject_a_truncated_varint_and_an_overflowing_integer() {
    assert_eq!(
        Binary::from_bytes::<i64>(&[0x81, 0x80]),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );
    assert!(matches!(
        Json::from_bytes::<i64>(br#""9223372036854775808""#),
        Err(typecast_json::Error::Decode {
            failure: typecast_json::DecodeFailure::NumberRange,
            ..
        })
    ));
}
