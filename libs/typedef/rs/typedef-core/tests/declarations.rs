use std::collections::BTreeMap;

use typedef_core::{FieldAccess, Requirement, Validatable, Validation, ValidationError};
use typedef_test_support::fixtures::declarations::{
    Feature, Level, LineLimitsOverlay, ScheduledProgram, Settings, SettingsOverlay, Signal,
};

#[test]
fn should_default_lists_and_records_to_their_literals() {
    let settings = Settings::default();

    assert_eq!(settings.extensions, ["src", "gs"]);
    assert_eq!(
        settings.levels,
        BTreeMap::from([(Level::Error, Signal::Kill)])
    );
    assert!(settings.variables.is_empty());
    assert_eq!(settings.line_limits, None);
}

#[test]
fn should_validate_the_keys_of_a_record() {
    let settings = Settings {
        aliases: Some(BTreeMap::from([("longer than 8".to_owned(), Vec::new())])),
        ..Settings::default()
    };

    let result = settings.validate(&Validation::Any);

    assert_eq!(
        result,
        Err(ValidationError::new(Requirement::MaxLength)
            .prepend_position(0)
            .prepend_position(9))
    );
}

#[test]
fn should_name_enumeration_keys_by_their_members() {
    let settings = Settings::default();

    let levels = settings
        .find_field("levels")
        .map(|value| format!("{value:?}"));

    assert_eq!(
        levels.as_deref(),
        Some(r#"Record([("Error", Member("Kill", 9))])"#)
    );
}

#[test]
fn should_declare_the_fields_a_struct_extends_first() {
    let program = ScheduledProgram {
        name: "backup".to_owned(),
        params: Vec::new(),
        user: "guest".to_owned(),
        delay: 5,
    };

    let names: Vec<&str> = program.fields().iter().map(|field| field.name).collect();

    assert_eq!(names, ["name", "params", "user", "delay"]);
    assert_eq!(
        program
            .find_field("user")
            .map(|value| format!("{value:?}"))
            .as_deref(),
        Some(r#"Text("guest")"#)
    );
}

#[test]
fn should_apply_only_the_changes_of_an_overlay() {
    let overlay = SettingsOverlay {
        greeting: Some("hi".to_owned()),
        levels: Some(BTreeMap::from([(Level::Warning, Signal::Hang)])),
        line_limits: Some(Some(LineLimitsOverlay {
            tags_per_line: Some(Some(4)),
            ..LineLimitsOverlay::default()
        })),
        ..SettingsOverlay::default()
    };

    let settings = overlay.apply(&Settings::default());

    assert_eq!(
        (settings.name.as_str(), settings.greeting.as_str()),
        ("tool", "hi")
    );
    assert_eq!(
        settings.levels,
        BTreeMap::from([(Level::Warning, Signal::Hang), (Level::Error, Signal::Kill)])
    );
    assert_eq!(
        settings
            .line_limits
            .map(|limits| (limits.text_per_line, limits.tags_per_line)),
        Some((256, Some(4)))
    );
}

#[test]
fn should_clear_a_nullable_struct_an_overlay_sets_to_null() {
    let original = SettingsOverlay {
        line_limits: Some(Some(LineLimitsOverlay::default())),
        ..SettingsOverlay::default()
    }
    .apply(&Settings::default());
    let overlay = SettingsOverlay {
        line_limits: Some(None),
        ..SettingsOverlay::default()
    };

    assert!(original.line_limits.is_some());
    assert_eq!(overlay.apply(&original).line_limits, None);
}

#[test]
fn should_parse_the_text_of_a_member() {
    assert_eq!("map-shorthand".parse(), Ok(Feature::MapShorthand));
    assert_eq!(
        "MapShorthand"
            .parse::<Feature>()
            .map_err(|error| error.to_string()),
        Err("`MapShorthand` isn't a member of `Feature`".to_owned())
    );
}
