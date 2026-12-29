use typedef_schema_definition::PatternTable;

#[test]
fn should_match_only_entire_texts() {
    let table = PatternTable::compile("[a-z0-9_]+").unwrap();

    let matches: Vec<bool> = ["user_1", "", "User", "a b", "abc!"]
        .iter()
        .map(|text| table.matches(text.as_bytes()))
        .collect();

    assert_eq!(matches, [true, false, false, false, false]);
}

#[test]
fn should_match_text_beyond_ascii() {
    let table = PatternTable::compile(r"\p{L}{2,3}").unwrap();

    let matches: Vec<bool> = ["éß", "日本語", "a", "日本語日"]
        .iter()
        .map(|text| table.matches(text.as_bytes()))
        .collect();

    assert_eq!(matches, [true, true, false, false]);
}

#[test]
fn should_distinguish_unicode_character_classes_and_reject_incomplete_utf8() {
    for (pattern, accepted, rejected) in [
        (r"\d+", "1２٣", "²"),
        (r"(?-u)\d+", "123", "1２٣"),
        (r"\w+", "é_日本9", "a-b"),
        (r"\s+", "\u{a0}\u{3000}\u{85}", "\u{200b}"),
        (r"\p{Cc}+", "\0\u{85}\u{9f}", "\u{a0}"),
        (r"\x00\t\n\r\x1b", "\0\t\n\r\x1b", "\0\t\n\r"),
        ("é{2,3}", "éé", "e\u{301}e\u{301}"),
        ("🦀|[α-ω]", "🦀", "Α"),
    ] {
        let table = PatternTable::compile(pattern).unwrap();

        assert!(table.matches(accepted.as_bytes()), "{pattern}");
        assert!(!table.matches(rejected.as_bytes()), "{pattern}");
        for invalid in [&[0x85][..], &[0xc3], &[0xf0, 0x9f], &[0xff]] {
            assert!(!table.matches(invalid), "{pattern} matched {invalid:?}");
        }
    }
}

#[test]
fn should_match_alternatives_where_one_is_a_prefix_of_another() {
    let table = PatternTable::compile("ab|abcd").unwrap();

    let matches: Vec<bool> = ["ab", "abc", "abcd"]
        .iter()
        .map(|text| table.matches(text.as_bytes()))
        .collect();

    assert_eq!(matches, [true, false, true]);
}

#[test]
fn should_refuse_what_isnt_a_pattern() {
    let pattern = "(a";

    let error = PatternTable::compile(pattern).unwrap_err();

    assert!(
        error.starts_with("it is not a valid regular expression"),
        "{error}"
    );
}

#[test]
fn should_refuse_a_table_past_its_size() {
    let pattern = r"\p{L}{1,16}";

    let error = PatternTable::compile(pattern).unwrap_err();

    assert!(
        error.starts_with("it compiles to a matcher larger than 256 KiB"),
        "{error}"
    );
}

#[test]
fn should_reject_any_text_for_a_pattern_of_the_empty_text() {
    let table = PatternTable::compile("").unwrap();

    assert!(table.matches(b""));
    assert!(!table.matches(b"a"));
}
