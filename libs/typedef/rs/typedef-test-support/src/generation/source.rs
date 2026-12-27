pub struct RustSource;

impl RustSource {
    pub fn compact(source: &impl std::fmt::Display) -> String {
        let text = source.to_string();
        let mut compact = String::with_capacity(text.len());
        let mut in_string = false;
        let mut escaped = false;

        for char in text.chars() {
            if in_string {
                compact.push(char);

                if escaped {
                    escaped = false;
                } else if char == '\\' {
                    escaped = true;
                } else if char == '"' {
                    in_string = false;
                }
            } else if char == '"' {
                in_string = true;
                compact.push(char);
            } else if !char.is_whitespace() {
                compact.push(char);
            }
        }

        compact
    }
}
