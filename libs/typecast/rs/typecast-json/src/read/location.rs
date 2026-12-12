use crate::error::Location;

/// Locations are computed only for errors.
pub(crate) struct TextLocation<'de> {
    text: &'de str,
}

impl<'de> TextLocation<'de> {
    pub(crate) fn new(text: &'de str) -> Self {
        Self { text }
    }

    /// Lines and columns are 1-based; columns count characters, not bytes.
    pub(crate) fn locate(&self, path: impl Into<String>, index: usize) -> Location {
        let prefix = &self.text.as_bytes()[..index];
        let line_start = prefix
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |newline_index| newline_index + 1);
        let line = prefix.split(|&byte| byte == b'\n').count();
        let column = self.text[line_start..index].chars().count() + 1;

        Location {
            path: path.into(),
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
        }
    }
}
