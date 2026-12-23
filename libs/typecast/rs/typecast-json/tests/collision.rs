use std::collections::BTreeMap;

use typecast_binary::Binary;
use typecast_core::{Codec, ValidatedDecode};
use typecast_json::{Json, JsonReader};
use typedef_core::Validation;

use crate::support::collision;

#[test]
fn should_keep_codec_bindings_distinct() {
    let value = collision::Bindings {
        reader: 3,
        field_reader: 7,
        field_writer: "a".into(),
        writer: 1,
        validation: 2,
        field_validation: "b".into(),
        field_flags: 4,
        flags: 5,
    };
    let bytes = Binary::to_bytes(&value).expect("encodes");
    assert_eq!(
        Binary::from_bytes::<collision::Bindings>(&bytes).expect("decodes"),
        value
    );
    assert_eq!("Err".parse(), Ok(collision::Binary::Err));
}

fn create_collision_result() -> collision::Result {
    collision::Result {
        value: collision::Value {
            amount: 3,
            label: "three".to_owned(),
            tags: vec!["a".to_owned(), "b".to_owned()],
        },
        error: Some(collision::Error::Invalid {
            reason: "late".to_owned(),
        }),
        text: collision::String {
            text: "short".to_owned(),
            mode: collision::Binary::Off,
        },
        option: collision::Option {
            choice: Some(collision::Binary::On),
            value: Some(collision::Value::default()),
        },
        counts: BTreeMap::from([("one".to_owned(), 1)]),
    }
}

#[test]
fn should_round_trip_prelude_and_runtime_name_collisions_through_both_codecs() {
    let collision_result = create_collision_result();
    let json = Json::to_bytes(&collision_result).expect("encodes");
    let binary = Binary::to_bytes(&collision_result).expect("encodes");

    assert_eq!(
        String::from_utf8(json.clone()).expect("JSON text"),
        r#"{"value":{"amount":3,"label":"three","tags":["a","b"]},"error":{"Invalid":{"reason":"late"}},"text":{"text":"short","mode":"Off"},"option":{"choice":"On","value":{"amount":7,"label":"none","tags":[]}},"counts":{"one":1}}"#
    );
    assert_eq!(
        Json::from_bytes::<collision::Result>(&json).expect("decodes"),
        collision_result
    );
    assert_eq!(
        Binary::from_bytes::<collision::Result>(&binary).expect("decodes"),
        collision_result
    );
}

#[test]
fn should_decode_defaults_for_prelude_name_collisions() {
    let collision_result: collision::Result = Json::from_bytes(b"{}").expect("decodes");

    assert_eq!(collision_result, collision::Result::default());
    assert_eq!(
        (
            collision_result.text.text.as_str(),
            collision_result.text.mode,
            collision_result.value.amount
        ),
        ("text", collision::Binary::On, 7)
    );
}

#[test]
fn should_validate_a_field_with_a_prelude_name_collision() {
    let mut reader = JsonReader::new(br#"{"text":{"text":"far too long"}}"#).with_validation(true);
    let failure = <collision::Result as ValidatedDecode<Json>>::decode_with_validation(
        &mut reader,
        &Validation::Any,
    )
    .expect_err("text has at most 8 characters");

    assert!(failure.to_string().contains("text"), "{failure}");
}
