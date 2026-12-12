#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutError {
    item: String,
}

impl LayoutError {
    pub(crate) fn new(item: String) -> Self {
        Self { item }
    }
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "termbase doesn't support {}", self.item)
    }
}

impl std::error::Error for LayoutError {}
