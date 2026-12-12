use typecast_termbase::{Error, FieldFailure};

use crate::support::scene::{Note, Point, Scene, Shape, create_scene};
use crate::support::values::{create_text, decode, encode, find_failure};

#[test]
fn should_write_every_number_then_every_string() {
    let text = encode(&create_scene());
    let values = "18446744073709551615,-128,16384,-9007199254740993,1,4,-3,4,2,0,0,10,-20,2,2,1,-2,0,16,1,4,2,3,0,4,0,1,1,2,4278190335,2,3,4,2,3,2,3,4,2,2,12.5,90,1,-0.00390625,0.0000001,0.30000000000000004,1,2,1,7,0,2,1,9,0";

    assert_eq!(
        text,
        [
            values,
            "|a;b~e~a~n~r~tt\u{1f600}rootonehi",
            &create_text(&[0, 0x4000, 1, 3, 255, 4095, 16383, 0, 255]),
            "~tcaption",
        ]
        .concat()
    );
    assert_eq!(decode::<Scene>(&text), Ok(create_scene()));
}

#[test]
fn should_reject_brackets_and_spaces_in_the_numbers() {
    assert_eq!(decode::<Vec<Point>>("0|"), Ok(Vec::new()));
    assert_eq!(
        find_failure::<Vec<Point>>("1,[1,2]|"),
        "[0].x is \"[1\", not a number"
    );
    assert_eq!(
        find_failure::<Vec<Point>>("1,1, 2|"),
        "[0].y is \" 2\", not a number"
    );
}

#[test]
fn should_write_a_struct_without_numbers_as_lengths_and_text() {
    let note = Note {
        author: "a".to_owned(),
        lines: vec!["bc".to_owned()],
    };

    assert_eq!(encode(&note), "1,1,2|abc");
}

#[test]
fn should_name_the_variant_and_field_path_of_a_failing_value() {
    assert_eq!(
        decode::<Shape>("2,1,2.5,2|hi"),
        Err(Error::Field(FieldFailure {
            variant: Some(2),
            message: "at.y is 2.5, not an integer".to_owned(),
        }))
    );
    assert_eq!(
        find_failure::<Scene>(&encode(&create_scene()).replacen(",4278190335,", ",-1,", 1)),
        "shapes[1].color is -1, outside 0 to 4294967295"
    );
}

#[test]
fn should_reject_values_outside_the_grammar_or_the_type() {
    let cases = [
        ("1,0.5|", "at.x is 0.5, not an integer"),
        ("1,1e3|", "at.x is \"1e3\", not a number"),
        ("1,null|", "at.x is \"null\", not a number"),
        ("1,,2|", "at.x is \"\", not a number"),
        ("1|", "at.x is missing"),
        ("|", "the next value is missing"),
        ("1,1,2,3,4|", "the numbers continue after the last value"),
        ("1,1,2,3|x", "the strings continue after the last string"),
        (
            "2,1,2,5|hi",
            "text is 5 characters long, past the end of the strings",
        ),
        ("3,2,1|\u{8000}", "pixels ends inside a unit value"),
        (
            "3,2,1|A",
            "pixels has a character outside the termbase units",
        ),
        ("9|", "no variant 9 of `Shape`"),
    ];

    for (text, message) in cases {
        let message = message.to_owned();
        let failure = find_failure::<Shape>(text);

        assert!(failure.ends_with(&message), "{text}: {failure}");
    }
}
