use std::collections::BTreeMap;

use typedef_core::{Bytes, Fixed32, Requirement, Validatable, Validation, ValidationError};
use typedef_test_support::fixtures::{LOWERCASE, NAME, SCORE, SCORED_NAMES, SCORES};

#[test]
fn should_match_only_texts_of_its_pattern() {
    let matches = ["abc", "", "aBc", "a1"].map(|text| LOWERCASE.matches(text.as_bytes()));

    assert_eq!(matches, [true, false, false, false]);
}

#[test]
fn should_check_the_length_and_pattern_of_a_text() {
    let results = ["", "abcdefghi", "ab1", "abc"].map(|text| text.validate(&NAME));

    assert_eq!(
        results,
        [
            Err(ValidationError::new(Requirement::MinLength)),
            Err(ValidationError::new(Requirement::MaxLength)),
            Err(ValidationError::new(Requirement::Pattern)),
            Ok(()),
        ]
    );
}

#[test]
fn should_check_the_bounds_of_numbers() {
    let float = Validation::Float { min: 0.0, max: 1.0 };

    let results = [
        (-1_i32).validate(&SCORE),
        101_u8.validate(&SCORE),
        Fixed32(50).validate(&SCORE),
        f64::NAN.validate(&float),
        2.0_f32.validate(&float),
    ];

    assert_eq!(
        results,
        [
            Err(ValidationError::new(Requirement::Minimum)),
            Err(ValidationError::new(Requirement::Maximum)),
            Ok(()),
            Err(ValidationError::new(Requirement::Minimum)),
            Err(ValidationError::new(Requirement::Maximum)),
        ]
    );
}

#[test]
fn should_report_the_position_of_an_item_that_breaks_its_requirement() {
    let scores = vec![10_u8, 200];
    let record = BTreeMap::from([("a".to_owned(), 1_u8), ("b".to_owned(), 101)]);

    let results = [scores.validate(&SCORES), record.validate(&SCORED_NAMES)];

    assert_eq!(
        results,
        [
            Err(ValidationError::new(Requirement::Maximum).prepend_position(1)),
            Err(ValidationError::new(Requirement::Maximum).prepend_position(1)),
        ]
    );
}

#[test]
fn should_check_the_keys_of_a_record() {
    let record = BTreeMap::from([("a".to_owned(), 1_u8), ("B".to_owned(), 2)]);

    let result = record.validate(&SCORED_NAMES);

    assert_eq!(
        result,
        Err(ValidationError::new(Requirement::Pattern).prepend_position(0))
    );
}

#[test]
fn should_check_how_many_items_a_list_has() {
    let scores = vec![1_u8; 4];

    let result = scores.validate(&SCORES);

    assert_eq!(result, Err(ValidationError::new(Requirement::MaxLength)));
}

#[test]
fn should_check_bytes_and_optional_values() {
    let length = Validation::Length {
        min: 2,
        max: 4,
        pattern: None,
    };

    let results = [
        Bytes(vec![1]).validate(&length),
        Option::<String>::None.validate(&NAME),
        Some("A".to_owned()).validate(&NAME),
    ];

    assert_eq!(
        results,
        [
            Err(ValidationError::new(Requirement::MinLength)),
            Ok(()),
            Err(ValidationError::new(Requirement::Pattern)),
        ]
    );
}

#[test]
fn should_put_outer_positions_first_in_the_path() {
    let error = ValidationError::new(Requirement::Pattern)
        .prepend_position(2)
        .prepend_position(0);

    assert_eq!(error.path, [0, 2]);
    assert_eq!(error.to_string(), "doesn't match the pattern at [0, 2]");
}
