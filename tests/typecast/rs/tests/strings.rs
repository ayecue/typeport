use std::path::Path;
use std::{env, fs};

use serde::Deserialize;
use typecast_binary::{Binary, BinaryReader, Error};
use typecast_core::{Codec, Decode};
use typecast_test_support::binary::strings;
use typedef_core::{Requirement, ValidationError};

#[derive(Deserialize)]
struct TypecastVector {
    strings: Vec<StringCase>,
}

#[derive(Deserialize)]
struct StringCase {
    name: String,
    body: String,
    failure: Option<String>,
}

fn load_cases() -> Vec<StringCase> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors/compatibility.json");
    let text = fs::read_to_string(path).unwrap();

    serde_json::from_str::<TypecastVector>(&text)
        .unwrap()
        .strings
}

fn parse_requirement(name: &str) -> Requirement {
    match name {
        "minLength" => Requirement::MinLength,
        "maxLength" => Requirement::MaxLength,
        "pattern" => Requirement::Pattern,
        other => panic!("unknown requirement: {other}"),
    }
}

#[test]
fn should_validate_utf16_fields_by_utf8_length_and_pattern() {
    for case in load_cases() {
        let failure = case.failure.as_deref().map(parse_requirement);
        let value = strings::TextSample {
            title: "é".into(),
            body: case.body.clone(),
            labels: [("東".into(), vec!["🙂".into()])].into(),
            lines: vec![None, Some("λ".into())],
            suffix: "Z".into(),
        };
        let bytes = Binary::to_bytes(&value).unwrap();

        assert_eq!(
            Binary::from_bytes::<strings::TextSample>(&bytes).unwrap(),
            value
        );

        let mut reader = BinaryReader::new(&bytes).with_validation(true);
        let result = strings::TextSample::decode(&mut reader);

        if let Some(requirement) = failure {
            assert_eq!(
                result,
                Err(Error::Invalid(
                    ValidationError::new(requirement).prepend_position(1)
                ))
            );
        } else {
            assert_eq!(result.unwrap(), value);
            reader.verify_end().unwrap();
        }

        if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
            let root = Path::new(&folder);

            fs::write(root.join(format!("{}.bin", case.name)), &bytes).unwrap();

            if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
                for relative in [
                    format!("{}.dotnet.bin", case.name),
                    format!("typescript/{}.bin", case.name),
                ] {
                    let peer_bytes = fs::read(root.join(relative)).unwrap();

                    assert_eq!(peer_bytes, bytes);
                    assert_eq!(
                        Binary::from_bytes::<strings::TextSample>(&peer_bytes).unwrap(),
                        value
                    );
                }
            }
        }
    }
}
