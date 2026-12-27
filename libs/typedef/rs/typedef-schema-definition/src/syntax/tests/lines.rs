use super::{SourcePosition, Span};

#[test]
fn should_count_unicode_columns_across_line_breaks_and_at_eof() {
    let text = "a🚀\u{feff}字\n\n  é \r\nc\0\t_\n\u{0302}\n";
    let mut position = SourcePosition::new(text);

    for offset in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
        let prefix = &text[..offset];
        let expected = Span {
            line: prefix.matches('\n').count() + 1,
            column: prefix.rsplit('\n').next().unwrap().chars().count() + 1,
        };

        assert_eq!(position.advance_to(offset), expected);
        assert_eq!(position.advance_to(offset), expected);
    }
}
