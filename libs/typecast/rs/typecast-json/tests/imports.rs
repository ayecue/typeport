use typecast_binary::Binary;
use typecast_core::{Codec, Encode, ValidatedDecode};
use typecast_json::{Json, JsonReader, JsonWriter};
use typedef_core::Validation;

use crate::support::{gauge, limits, panel, ruler, screen};

#[test]
fn should_preserve_custom_and_borrowed_record_keys() {
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    struct Key;
    impl typedef_core::RecordKey for Key {
        fn as_key(&self) -> &'static str {
            "custom"
        }
    }

    let entries = std::collections::BTreeMap::from([(Key, true)]);
    let borrowed = std::collections::BTreeMap::from([("custom", true)]);

    assert_eq!(
        Json::to_bytes(&entries).unwrap(),
        Json::to_bytes(&borrowed).unwrap()
    );
}

#[test]
fn should_check_enum_keys_and_values_at_the_effective_minor() {
    let entries = std::collections::BTreeMap::from([(ruler::Unit::Inch, true)]);
    let mut writer = Json::create_writer(Vec::new(), 0);

    assert!(Encode::<Json>::encode(&ruler::Unit::Inch, &mut writer).is_err());
    assert!(Encode::<Json>::encode(&entries, &mut writer).is_err());

    let mut writer = Json::create_writer(Vec::new(), 0);

    writer
        .write_at_minor(1, |writer| Encode::<Json>::encode(&entries, writer))
        .expect("available at 1");
    assert_eq!(writer.minor(), 0);
    assert_eq!(Json::into_bytes(writer), br#"{"Inch":true}"#);
    assert_eq!(JsonWriter::default().minor(), JsonWriter::new().minor());
}

#[test]
fn should_encode_types_from_a_schema_import_with_its_codecs() {
    let screen = screen::Screen {
        limits: limits::Limits {
            text_per_line: 80,
            tags_per_line: Some(4),
        },
        level: limits::Level::Info,
        lines: 3,
    };
    let json = Json::to_bytes(&screen).expect("encodes");
    let binary = Binary::to_bytes(&screen).expect("encodes");

    assert_eq!(
        String::from_utf8(json.clone()).expect("JSON text"),
        r#"{"limits":{"textPerLine":80,"tagsPerLine":4},"level":"Info","lines":3}"#
    );
    assert_eq!(
        Json::from_bytes::<screen::Screen>(&json).expect("decodes"),
        screen
    );
    assert_eq!(
        Binary::from_bytes::<screen::Screen>(&binary).expect("decodes"),
        screen
    );
}

#[test]
fn should_write_fields_of_an_inline_schema_import_beside_its_own() {
    let terminal: screen::Terminal =
        Json::from_bytes(br#"{"name":"t","textPerLine":40}"#).expect("decodes");

    assert_eq!(
        (terminal.name.as_str(), terminal.limits.text_per_line),
        ("t", 40)
    );
    assert_eq!(
        String::from_utf8(Json::to_bytes(&terminal).expect("encodes")).expect("JSON text"),
        r#"{"name":"t","textPerLine":40}"#
    );
}

#[test]
fn should_validate_a_schema_import_as_its_schema_declares_it() {
    let mut reader = JsonReader::new(br#"{"limits":{"textPerLine":0}}"#).with_validation(true);
    let failure = panel::Panel::decode_with_validation(&mut reader, &Validation::Any)
        .expect_err("text_per_line is at least 1");

    assert!(failure.to_string().contains("textPerLine"), "{failure}");
}

#[test]
fn should_write_schema_imports_at_the_import_minor() {
    let gauge = gauge::Gauge {
        ruler: ruler::Ruler {
            length: 30,
            marks: 7,
        },
        rulers: vec![ruler::Ruler {
            length: 1,
            marks: 2,
        }],
        unit: ruler::Unit::Inch,
        reading: Some(gauge::Reading::Measured(ruler::Ruler {
            length: 4,
            marks: 9,
        })),
        label: "gauge".to_owned(),
    };
    let mut writer = Binary::create_writer(Vec::new(), 0);

    typecast_core::Encode::<Binary>::encode(&gauge, &mut writer).expect("encodes at minor 0");

    let binary = Binary::into_bytes(writer);
    let mut reader = Binary::create_reader(&binary, 0, false);
    let binary_gauge: gauge::Gauge =
        typecast_core::Decode::<Binary>::decode(&mut reader).expect("decodes at minor 0");
    let mut writer = Json::create_writer(Vec::new(), 0);

    typecast_core::Encode::<Json>::encode(&gauge, &mut writer).expect("encodes at minor 0");

    assert_eq!(binary_gauge, gauge);
    assert_eq!(
        String::from_utf8(Json::into_bytes(writer)).expect("JSON text"),
        r#"{"ruler":{"length":30,"marks":7},"rulers":[{"length":1,"marks":2}],"unit":"Inch","reading":{"Measured":{"length":4,"marks":9}}}"#
    );
}

#[test]
fn should_use_types_and_constants_from_a_schema_import() {
    let screen = screen::Screen::default();
    let limits: limits::Limits = screen.limits;
    let level: limits::Level = screen.level;

    assert_eq!(
        (
            limits.text_per_line,
            limits.tags_per_line,
            level,
            screen.lines
        ),
        (256, None, limits::Level::Error, limits::MAX_LINES)
    );
}

#[test]
fn should_use_types_from_a_schema_import_with_an_alias() {
    let panel = panel::Panel::default();
    let limits: limits::Limits = panel.limits;

    assert_eq!(
        (limits.text_per_line, panel.level),
        (256, limits::Level::Info)
    );
}
