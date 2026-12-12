use typecast_core::Decode;
use typecast_json::{DecodeFailure, Error, JsonReader, Location};
use typedef_core::{Requirement, ValidationError};

use crate::support::declarations::{
    Account, Change, Dialect, Feature, GameProgram, Level, LineLimits, Output, Profile,
    ScheduledProgram, Settings, SettingsOverlay, Signal, Tool,
};
use crate::support::values::{create_settings, decode, decode_with_validation, encode};

#[test]
fn should_read_a_struct_back_as_it_was_written() {
    for value in [Settings::default(), create_settings()] {
        assert_eq!(decode::<Settings>(&encode(&value)), Ok(value));
    }
}

#[test]
fn should_read_a_field_by_its_previous_name_and_write_it_by_its_name() {
    let account = decode::<Account>(r#"{"userName":"root"}"#);

    assert_eq!(
        account,
        Ok(Account {
            login: "root".to_owned()
        })
    );
    assert_eq!(encode(&account.unwrap()), r#"{"login":"root"}"#);
}

#[test]
fn should_write_fields_in_camel_case_and_nullable_values_as_null() {
    assert_eq!(
        encode(&LineLimits::default()),
        r#"{"textPerLine":256,"tagsPerLine":null}"#
    );
}

#[test]
fn should_omit_absent_optional_fields_and_write_members_and_records_by_name() {
    let json = encode(&create_settings());

    assert!(json.contains(r#""level":"Warning""#), "{json}");
    assert!(
        json.contains(r#""levels":{"Info":"Hang","Error":"Kill"}"#),
        "{json}"
    );
    assert!(!encode(&Settings::default()).contains("\"level\""));
}

#[test]
fn should_read_the_defaults_of_an_absent_struct_field() {
    assert_eq!(
        decode::<Tool>("{}"),
        Ok(Tool {
            schema: None,
            settings: Settings::default(),
            dialect: Dialect::JavaScript,
        })
    );
}

#[test]
fn should_write_and_read_a_field_by_its_json_name() {
    let tool = Tool {
        schema: Some("./tool.json".to_owned()),
        settings: Settings::default(),
        dialect: Dialect::JavaScript,
    };

    assert!(encode(&tool).starts_with(r#"{"$schema":"./tool.json","#));
    assert_eq!(decode::<Tool>(r#"{"$schema":"./tool.json"}"#), Ok(tool));
}

#[test]
fn should_write_and_read_the_members_of_an_enumeration_tagged_lower_case_in_lowercase() {
    let tool = Tool {
        dialect: Dialect::MiniScript,
        ..Tool::default()
    };

    assert!(
        encode(&tool).ends_with(r#""dialect":"miniscript"}"#),
        "{}",
        encode(&tool)
    );
    assert_eq!(decode::<Tool>(r#"{"dialect":"miniscript"}"#), Ok(tool));
}

#[test]
fn should_read_the_defaults_of_absent_fields() {
    assert_eq!(decode::<Settings>("{}"), Ok(Settings::default()));
}

#[test]
fn should_read_fields_in_any_order_and_skip_unknown_ones() {
    assert_eq!(
        decode::<LineLimits>(
            r#"{ "unknown": [1, {"a": null}], "tagsPerLine": 4, "textPerLine": 9 }"#
        ),
        Ok(LineLimits {
            text_per_line: 9,
            tags_per_line: Some(4),
        })
    );
}

#[test]
fn should_write_the_fields_of_extended_structs_into_one_object() {
    let program = ScheduledProgram {
        name: "backup".to_owned(),
        params: vec!["-q".to_owned()],
        user: "guest".to_owned(),
        delay: 30,
    };

    assert_eq!(
        encode(&program),
        r#"{"name":"backup","params":["-q"],"user":"guest","delay":30}"#
    );
    assert_eq!(decode::<ScheduledProgram>(&encode(&program)), Ok(program));
}

#[test]
fn should_reject_unknown_fields_of_structs_and_variants_when_the_reader_rejects_them() {
    let decode_program_error = |text: &'static str| {
        let mut reader = JsonReader::new(text.as_bytes()).with_unknown_field_rejection(true);

        ScheduledProgram::decode(&mut reader)
            .unwrap_err()
            .to_string()
    };
    let decode_output_error = |text: &'static str| {
        let mut reader = JsonReader::new(text.as_bytes()).with_unknown_field_rejection(true);

        Output::decode(&mut reader).unwrap_err().to_string()
    };

    assert_eq!(
        decode_program_error(r#"{"name":"a","delay":1,"usr":"b"}"#),
        "`usr` at line 1, column 23: `usr` isn't a field of `ScheduledProgram`"
    );
    assert_eq!(
        decode_output_error(r#"{"File":{"path":"/a","apend":true}}"#),
        "`File.apend` at line 1, column 22: `apend` isn't a field of `Output.File`"
    );
    assert_eq!(
        decode_output_error(r#"{"Nothing":{"x":1}}"#),
        "`Nothing.x` at line 1, column 13: `x` isn't a field of `Output.Nothing`"
    );
}

#[test]
fn should_skip_unknown_fields_by_default() {
    let mut reader = JsonReader::new(br#"{"name":"a","delay":1,"usr":"b"}"#);

    assert!(ScheduledProgram::decode(&mut reader).is_ok());
}

#[test]
fn should_write_kebab_case_members_variants_and_record_keys() {
    let changes = [
        (Change::SetName("a".to_owned()), r#"{"set-name":"a"}"#),
        (Change::ResetAll, r#"{"reset-all":{}}"#),
    ];

    assert_eq!(encode(&Feature::MapShorthand), r#""map-shorthand""#);
    assert_eq!(
        decode::<Feature>(r#""map-shorthand""#),
        Ok(Feature::MapShorthand)
    );
    assert!(decode::<Feature>(r#""MapShorthand""#).is_err());
    assert_eq!(encode(&Feature::StrictMode), r#""Strict""#);
    assert_eq!(decode::<Feature>(r#""Strict""#), Ok(Feature::StrictMode));
    assert!(encode(&Settings::default()).contains(r#""features":{"number-literals":false}"#));
    for (change, json) in changes {
        assert_eq!(encode(&change), json);
        assert_eq!(decode::<Change>(json), Ok(change));
    }
}

#[test]
fn should_write_a_union_as_an_object_with_its_variant() {
    let outputs = [
        (Output::Text("hi".to_owned()), r#"{"Text":"hi"}"#),
        (
            Output::File {
                path: "/log".to_owned(),
                append: true,
            },
            r#"{"File":{"path":"/log","append":true}}"#,
        ),
        (Output::Nothing, r#"{"Nothing":{}}"#),
    ];

    for (output, json) in outputs {
        assert_eq!(encode(&output), json);
        assert_eq!(decode::<Output>(json), Ok(output));
    }
}

#[test]
fn should_read_overlays_with_absent_and_null_fields() {
    let profile =
        decode::<Profile>(r#"{"settings":{"maxChars":100,"lineLimits":null},"program":null}"#);

    assert_eq!(
        profile,
        Ok(Profile {
            extends: None,
            settings: Some(SettingsOverlay {
                max_chars: Some(100),
                line_limits: Some(None),
                ..SettingsOverlay::default()
            }),
            program: None,
        })
    );
}

#[test]
fn should_report_a_missing_required_field_at_its_object() {
    assert_eq!(
        decode::<GameProgram>("{\n  \"user\": \"root\"\n}"),
        Err(Error::Decode {
            failure: DecodeFailure::MissingField("name"),
            location: Location {
                path: String::new(),
                line: 1,
                column: 1,
            },
        })
    );
}

#[test]
fn should_report_the_path_line_and_column_of_a_value_of_another_type() {
    let error = decode::<Settings>("{\n  \"lineLimits\": {\n    \"textPerLine\": \"many\"\n  }\n}")
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "`lineLimits.textPerLine` at line 3, column 20: expected a number, not a string"
    );
}

#[test]
fn should_report_where_a_value_violates_its_requirement() {
    assert_eq!(
        decode_with_validation::<Settings>(r#"{"aliases":{"ls":[],"":["x"]}}"#),
        Err(Error::Invalid {
            error: ValidationError::new(Requirement::MinLength),
            location: Some(Location {
                path: r#"aliases[""]"#.to_owned(),
                line: 1,
                column: 21,
            }),
            description: "fewer bytes, items or entries than the 1 required".to_owned(),
        })
    );
    assert_eq!(
        decode_with_validation::<Settings>(r#"{"maxChars": 0}"#)
            .unwrap_err()
            .to_string(),
        "`maxChars` at line 1, column 14: below the minimum of 1"
    );
}

#[test]
fn should_reject_an_unknown_variant_or_member() {
    assert_eq!(
        decode::<Output>(r#"{"Pipe":{}}"#).unwrap_err().to_string(),
        "`Pipe` at line 1, column 9: `Pipe` isn't a variant of `Output`"
    );
    assert_eq!(
        decode::<Output>(r#"{"Text":"a","Nothing":{}}"#)
            .unwrap_err()
            .to_string(),
        "line 1, column 1: a union value is an object with exactly one entry, named after its variant"
    );
    assert_eq!(
        decode::<Settings>(r#"{"level":"Loud"}"#)
            .unwrap_err()
            .to_string(),
        "`level` at line 1, column 10: `Loud` isn't a member of `Level`; the members are `Info`, `Warning`, `Error`"
    );
}

#[test]
fn should_read_the_last_entry_of_a_key_that_appears_twice_as_json_parse_does() {
    assert_eq!(
        decode::<Settings>(r#"{"name":"a","name":"b"}"#).map(|settings| settings.name),
        Ok("b".to_owned())
    );
    assert_eq!(
        decode::<Settings>(r#"{"levels":{"Info":"Hang","Info":"Kill"}}"#)
            .map(|settings| settings.levels.get(&Level::Info).copied()),
        Ok(Some(Signal::Kill))
    );
    assert_eq!(
        decode::<LineLimits>(r#"{"other":1,"other":2}"#),
        Ok(LineLimits::default())
    );
}

#[test]
fn should_read_an_integer_written_with_a_fraction_or_an_exponent_as_json_parse_does() {
    assert_eq!(
        decode::<LineLimits>(r#"{"textPerLine":1.0,"tagsPerLine":1e2}"#),
        Ok(LineLimits {
            text_per_line: 1,
            tags_per_line: Some(100),
        })
    );
    assert_eq!(
        decode::<LineLimits>(r#"{"textPerLine":1.5}"#)
            .unwrap_err()
            .to_string(),
        "`textPerLine` at line 1, column 16: expected an integer, not a fraction"
    );
}

#[test]
fn should_report_a_syntax_error_before_the_values_before_it() {
    assert_eq!(
        decode::<Settings>(r#"{"maxChars":"many",}"#)
            .unwrap_err()
            .to_string(),
        "line 1, column 20: expected a key"
    );
}

#[test]
fn should_skip_a_record_entry_whose_key_is_not_a_member_only_when_the_reader_skips_unknown_record_keys()
 {
    let text = r#"{"levels":{"Fatal":"Kill","Info":"Hang"}}"#;
    let levels = {
        let mut reader = JsonReader::new(text.as_bytes()).with_unknown_record_key_skip(true);

        Settings::decode(&mut reader).map(|settings| settings.levels)
    };

    assert_eq!(
        levels,
        Ok(std::collections::BTreeMap::from([(
            Level::Info,
            Signal::Hang
        )]))
    );
    assert_eq!(
        decode::<Settings>(text).map_err(|error| error.to_string()),
        Err("`levels.Fatal` at line 1, column 12: `Fatal` isn't a member of `Level`; the members are `Info`, `Warning`, `Error`".to_owned())
    );
}
