use crate::model::Span;

/// Line start offsets, to turn a byte offset into a one-based line and character column.
pub(crate) struct LineIndex<'a> {
    source: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        let starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect();

        Self { source, starts }
    }

    pub(crate) fn locate(&self, offset: usize) -> Span {
        let line = self.starts.partition_point(|&start| start <= offset);
        let start = self.starts[line - 1];

        Span {
            line,
            column: self.source[start..offset].chars().count() + 1,
        }
    }
}
