#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentationRef(Vec<String>);

impl DocumentationRef {
    #[must_use]
    pub fn from_lines(lines: Vec<String>) -> Self {
        Self(lines)
    }

    pub(crate) fn push(&mut self, line: String) {
        self.0.push(line);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.0
    }
}

/// One-based line and column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}
