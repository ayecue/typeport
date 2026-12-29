use std::path::Path;
use std::{env, fs};

use serde::Deserialize;
use typecast_binary::{Binary, DecodeFailure, Error};
use typecast_core::Codec;
use typecast_json::Json;

#[derive(Deserialize)]
struct TypecastVector {
    integers: IntegerVector,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IntegerVector {
    value: String,
    binary_bytes: Vec<u8>,
    truncated_varint: Vec<u8>,
    overflow_json: String,
}

fn load_vector() -> IntegerVector {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors/compatibility.json");
    let text = fs::read_to_string(path).unwrap();

    serde_json::from_str::<TypecastVector>(&text)
        .unwrap()
        .integers
}

#[test]
fn should_preserve_an_integer_beyond_javascript_number_precision() {
    let vector = load_vector();
    let json = format!("\"{}\"", vector.value);
    let expected_value: i64 = vector.value.parse().unwrap();
    let value = Json::from_bytes::<i64>(json.as_bytes()).unwrap();

    assert_eq!(value, expected_value);

    let bytes = Binary::to_bytes(&value).unwrap();

    assert_eq!(bytes, vector.binary_bytes);
    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        let root = Path::new(&folder);

        fs::write(root.join("integer.bin"), &bytes).unwrap();

        if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
            let dotnet_json = fs::read(root.join("integer.json")).unwrap();

            assert_eq!(
                Json::from_bytes::<i64>(&dotnet_json).unwrap(),
                expected_value
            );

            let ts_bin = fs::read(root.join("typescript/integer.bin")).unwrap();

            assert_eq!(Binary::from_bytes::<i64>(&ts_bin).unwrap(), expected_value);
        }
    }
}

#[test]
fn should_reject_a_truncated_varint_and_an_overflowing_integer() {
    let vector = load_vector();

    assert_eq!(
        Binary::from_bytes::<i64>(&vector.truncated_varint),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );

    let overflow = format!("\"{}\"", vector.overflow_json);

    assert!(matches!(
        Json::from_bytes::<i64>(overflow.as_bytes()),
        Err(typecast_json::Error::Decode {
            failure: typecast_json::DecodeFailure::NumberRange,
            ..
        })
    ));
}
