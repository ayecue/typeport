pub struct PatternSource;

impl PatternSource {
    pub fn extract_from_pattern_lines(code: &str) -> Vec<String> {
        let prefix =
            "public static readonly global::Typeport.Typedef.Core.Validation.Pattern Pattern";

        code.lines()
            .filter_map(|line| {
                let suffix = line.trim().strip_prefix(prefix)?;
                let (_, payload) = suffix.split_once(".Decode(\"")?;
                let (text, _) = payload.split_once("\");").expect("a closing call");

                Some(text.to_owned())
            })
            .collect()
    }
}
