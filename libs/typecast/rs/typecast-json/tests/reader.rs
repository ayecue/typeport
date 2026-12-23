use typecast_json::{DecodeFailure, Error};
use typedef_core::{Bytes, Fixed64};

use crate::support::reader::create_syntax_error;
use crate::support::values::{decode, encode};

#[test]
fn should_read_64_bit_integers_from_strings() {
    assert_eq!(encode(&u64::MAX), format!("\"{}\"", u64::MAX));
    assert_eq!(
        decode::<i64>("\"-9007199254740993\""),
        Ok(-9_007_199_254_740_993)
    );
    assert_eq!(decode::<Fixed64>("\"7\""), Ok(Fixed64(7)));
    assert!(decode::<u64>("7").is_err());
}

#[test]
fn should_reject_fractions_and_numbers_out_of_range_for_integers() {
    assert!(decode::<u32>("1.5").is_err());
    assert_eq!(
        decode::<u8>("256").unwrap_err().to_string(),
        "line 1, column 1: the number is out of range"
    );
}

#[test]
fn should_reject_floats_beyond_the_range_of_their_type() {
    assert_eq!(decode::<f64>("1.5"), Ok(1.5));
    assert_eq!(
        decode::<f64>("1e400").unwrap_err().to_string(),
        "line 1, column 1: the number is out of range"
    );
}

#[test]
fn should_read_bytes_from_base64() {
    let bytes = Bytes(vec![0, 1, 254, 255]);

    assert_eq!(encode(&bytes), "\"AAH+/w==\"");
    assert_eq!(decode::<Bytes>("\"AAH+/w==\""), Ok(bytes));
    assert!(decode::<Bytes>("\"*\"").is_err());
}

#[test]
fn should_read_escapes_and_surrogate_pairs() {
    assert_eq!(
        decode::<String>(r#""a\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00""#),
        Ok("a\"\\/\u{8}\u{c}\n\r\té😀".to_owned())
    );
    assert!(decode::<String>(r#""\ud83d""#).is_err());
}

#[test]
fn should_read_escapes_between_runs_of_any_length() {
    for run_length in (0..40).chain([255, 256, 1023, 1024]) {
        for character in ["a", "é", "東", "🙂"] {
            let run = character.repeat(run_length);

            for (escape, expected) in [
                (r"\n", "\n"),
                (r"\\", "\\"),
                (r"\\\n", "\\\n"),
                (r"\u00e9", "é"),
                (r"\ud83d\ude00", "😀"),
            ] {
                assert_eq!(
                    decode::<String>(&format!("\"{escape}{run}{escape}{run}{escape}\"")),
                    Ok(format!("{expected}{run}{expected}{run}{expected}"))
                );
            }
        }
    }
}

#[test]
fn should_report_the_column_of_a_malformed_escape_after_long_runs() {
    let run = "é".repeat(100);

    for escape in [r"\x", r"\u12g4", r"\ud83d", r"\ud83d\n", r"\ude00"] {
        let error_column = |prefix: &str| {
            let error = decode::<String>(&format!("\"{prefix}{escape}\"")).unwrap_err();
            let message = error.to_string();
            let (location, reason) = message.split_once(": ").unwrap();
            let column: usize = location
                .strip_prefix("line 1, column ")
                .unwrap()
                .parse()
                .unwrap();

            (column, reason.to_owned())
        };
        let (column, reason) = error_column("");

        assert_eq!(
            error_column(&format!(r"{run}\n{run}")),
            (column + 202, reason)
        );
    }
}

#[test]
fn should_write_strings_without_bare_newlines() {
    assert_eq!(encode("line\nnext\u{1}"), r#""line\nnext\u0001""#);
    assert_eq!(decode::<String>(&encode("é\n\"")), Ok("é\n\"".to_owned()));
}

#[test]
fn should_report_the_line_and_column_of_a_syntax_error() {
    assert_eq!(
        decode::<Vec<u8>>("[\n  1,\n  2 3]"),
        Err(create_syntax_error("expected `,` or `]`", 3, 5))
    );
    assert_eq!(
        decode::<Vec<u8>>("[1] 2"),
        Err(create_syntax_error(
            "the document continues after its value",
            1,
            5
        ))
    );
    assert_eq!(
        decode::<String>("\"é\u{1}\""),
        Err(create_syntax_error(
            "a string contains an unescaped control character",
            1,
            3
        ))
    );
}

#[test]
fn should_reject_documents_nested_too_deep() {
    let document = format!("{}{}", "[".repeat(300), "]".repeat(300));

    assert!(matches!(
        decode::<Vec<u8>>(&document),
        Err(Error::Decode {
            failure: DecodeFailure::Depth(256),
            ..
        })
    ));
}

#[test]
fn should_check_the_values_it_skips() {
    assert_eq!(
        decode::<crate::support::declarations::LineLimits>(
            r#"{"unknown":[1,tru],"textPerLine":1}"#
        ),
        Err(create_syntax_error("expected a value", 1, 15))
    );
}
