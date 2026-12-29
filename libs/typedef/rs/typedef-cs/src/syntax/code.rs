const INDENT: &str = "    ";

#[derive(Debug, Default)]
pub struct CsCode {
    text: String,
    depth: usize,
    is_block_start: bool,
}

impl CsCode {
    /// One assembly attribute per runtime namespace, naming its marker of the contract the generated code needs.
    pub fn write_runtime_markers(&mut self, namespaces: &[&str]) {
        self.write_versioned_runtime_markers(namespaces, |_| typedef_schema::GENERATED_CODE_MARKER);
    }

    pub fn write_versioned_runtime_markers(
        &mut self,
        namespaces: &[&str],
        marker_for: impl Fn(&str) -> &'static str,
    ) {
        for namespace in namespaces {
            let attribute = marker_for(namespace).replacen("GENERATED_CODE", "GeneratedCode", 1);

            self.write_line(format!("[assembly: global::{namespace}.{attribute}]"));
        }

        self.write_line("");
    }

    /// An empty line directly after a block's `{` is skipped, so members can start with their separator.
    pub fn write_line(&mut self, line: impl AsRef<str>) {
        let line = line.as_ref();

        if line.is_empty() && self.is_block_start {
            return;
        }

        self.is_block_start = false;

        if !line.is_empty() {
            for _ in 0..self.depth {
                self.text.push_str(INDENT);
            }

            self.text.push_str(line);
        }

        self.text.push('\n');
    }

    pub fn write_block(&mut self, head: impl AsRef<str>, body: impl FnOnce(&mut Self)) {
        self.write_block_with_suffix(head, "", body);
    }

    pub fn write_block_with_suffix(
        &mut self,
        head: impl AsRef<str>,
        suffix: &str,
        body: impl FnOnce(&mut Self),
    ) {
        self.write_line(head);
        self.write_line("{");
        self.is_block_start = true;
        self.depth += 1;
        body(self);
        self.depth -= 1;
        self.write_line(format!("}}{suffix}"));
    }

    pub fn write_docs(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }

        self.write_line("/// <summary>");
        for line in lines {
            let mut text = String::new();

            for char in line.chars() {
                match char {
                    '&' => text.push_str("&amp;"),
                    '<' => text.push_str("&lt;"),
                    '>' => text.push_str("&gt;"),
                    char => text.push(char),
                }
            }

            self.write_line(format!("/// {}", text.trim_end()));
        }

        self.write_line("/// </summary>");
    }

    #[must_use]
    pub fn into_text(self) -> String {
        self.text
    }
}
