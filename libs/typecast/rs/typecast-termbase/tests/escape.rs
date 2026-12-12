use std::path::Path;

use typecast_termbase::{Escape, TermbaseReader, TermbaseWriter, Unit};

use crate::support::values::{create_text, decode, encode, find_failure};

const ESCAPE_CASES: [(char, &str); 5] = [
    ('\n', "~n"),
    ('\r', "~r"),
    ('\u{7}', "~a"),
    ('\u{1b}', "~e"),
    ('~', "~t"),
];

#[test]
fn should_write_each_line_ending_character_as_an_escape_and_read_it_back() {
    for (character, escape) in ESCAPE_CASES {
        let text = format!("a{character}b");
        let line = encode(text.as_str());

        assert_eq!(line, format!("4|a{escape}b"), "{character:?}");
        assert_eq!(decode::<String>(&line), Ok(text), "{character:?}");
    }
}

#[test]
fn should_count_text_with_escapes_in_the_length_and_keep_other_characters() {
    let text = "FIRST\nSECOND\r\n\u{1b}]gb;0|~t~\u{7}\u{1f600}~";
    let line = encode(&vec![text.to_owned(), "plain".to_owned()]);

    assert_eq!(
        line,
        "2,36,5|FIRST~nSECOND~r~n~e]gb;0|~tt~t~a\u{1f600}~tplain"
    );
    assert!(!line.contains(['\n', '\r', '\u{7}', '\u{1b}']), "{line:?}");
    assert_eq!(
        decode::<Vec<String>>(&line),
        Ok(vec![text.to_owned(), "plain".to_owned()])
    );
}

#[test]
fn should_read_by_replacing_the_escapes_in_table_order() {
    let texts = [
        "~n",
        "~~nn",
        "~t~n\n~",
        "\u{1b}~e~~e\r~r",
        "~a\u{7}~tt",
        "~\n~\r~\u{7}~\u{1b}~~",
    ];

    for text in texts {
        let mut text_with_escapes = String::new();

        Escape::write(text, &mut text_with_escapes);

        let decode_result = Escape::TABLE
            .iter()
            .fold(text_with_escapes.clone(), |text, (character, letter)| {
                text.replace(&format!("~{letter}"), &character.to_string())
            });

        assert_eq!(decode_result, text, "{text_with_escapes:?}");
        assert_eq!(
            Escape::read(&text_with_escapes).as_deref(),
            Ok(text),
            "{text_with_escapes:?}"
        );
    }
}

#[test]
fn should_reject_an_unknown_or_unfinished_escape() {
    assert_eq!(
        find_failure::<String>("2|~x"),
        "the next value has the unknown escape \"~x\""
    );
    assert_eq!(
        find_failure::<String>("2|a~"),
        "the next value ends inside an escape"
    );
    assert_eq!(
        find_failure::<Vec<String>>("2,1,1|~t"),
        "[0] ends inside an escape"
    );
}

#[test]
fn should_write_units_and_packed_bytes_without_escapes() {
    assert_eq!(Unit::from_char(Escape::CHARACTER), None);
    assert!(
        !"0123456789,-.E+|".contains(Escape::CHARACTER),
        "the numbers and separators never contain the escape character"
    );

    let mut writer = TermbaseWriter::new();
    let units: Vec<u16> = vec![0, 10, 13, 7, 27, 126, 16_383];
    let bytes = [10, 13, 7, 27, 126];

    writer.write_string("\n").expect("short");
    writer.write_units(&units).expect("short");
    writer.write_packed_bytes(&bytes);

    assert_eq!(
        writer.buffer(),
        format!(
            "~n{}{}",
            create_text(&units),
            create_text(&[0x0d0a, 0x360e, 0x1f8])
        )
    );

    let mut reader = TermbaseReader::new(writer.values(), writer.buffer());

    assert_eq!(reader.read_string(), Ok("\n".to_owned()));
    assert_eq!(reader.read_units::<u16>(), Ok(units));
    assert_eq!(reader.read_packed_bytes(bytes.len()), Ok(bytes.to_vec()));
    assert_eq!(reader.verify_end(), Ok(()));
}

#[test]
fn should_write_and_read_the_shared_string_cases() {
    let path =
        Path::new(env!("TYPECAST")).join("dotnet/typecast-termbase/tests/Fixtures/Strings.tsv");
    let cases = std::fs::read_to_string(path).expect("the string cases");
    let mut count = 0;

    for case in cases.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<&str> = case.split('\t').collect();

        match columns[..] {
            ["-", line, failure] => assert_eq!(find_failure::<String>(line), failure, "{line}"),
            [scalars, line] => {
                let text: String = scalars
                    .split_whitespace()
                    .map(|scalar| {
                        u32::from_str_radix(scalar, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .expect("a scalar value")
                    })
                    .collect();

                assert_eq!(encode(text.as_str()), line, "{scalars}");
                assert_eq!(decode::<String>(line), Ok(text), "{scalars}");
            }
            _ => panic!("a string case has two or three columns: {case:?}"),
        }

        count += 1;
    }

    assert!(count > 20, "{count}");
}
