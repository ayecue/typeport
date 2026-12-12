#[derive(Default)]
pub struct GreyScriptCode {
    text: String,
    depth: usize,
}

impl GreyScriptCode {
    pub fn write_line(&mut self, line: &str) {
        if !line.is_empty() {
            self.text.extend(std::iter::repeat_n('\t', self.depth));
            self.text.push_str(line);
        }

        self.text.push('\n');
    }

    pub fn write_block<T>(
        &mut self,
        header: &str,
        footer: &str,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.write_line(header);

        let result = self.write_inner_lines(body);

        self.write_line(footer);

        result
    }

    pub fn write_inner_lines<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        self.depth += 1;

        let result = body(self);

        self.depth -= 1;

        result
    }

    pub fn write_comment(&mut self, docs: &[String]) {
        for line in docs {
            if line.is_empty() {
                self.write_line("//");
            } else {
                self.write_line(&format!("// {line}"));
            }
        }
    }

    pub fn into_text(self) -> String {
        self.text
    }
}
