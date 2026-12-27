use crate::model::Span;

/// The lexer visits token starts in byte order. Columns count Unicode scalar values.
pub(super) struct SourcePosition<'a> {
    source: &'a str,
    offset: usize,
    span: Span,
}

impl<'a> SourcePosition<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            span: Span { line: 1, column: 1 },
        }
    }

    pub(super) fn advance_to(&mut self, offset: usize) -> Span {
        for ch in self.source[self.offset..offset].chars() {
            if ch == '\n' {
                self.span.line += 1;
                self.span.column = 1;
            } else {
                self.span.column += 1;
            }
        }

        self.offset = offset;

        self.span
    }
}

#[cfg(test)]
#[path = "tests/lines.rs"]
mod tests;
