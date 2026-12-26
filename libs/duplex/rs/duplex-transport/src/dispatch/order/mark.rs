#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FragmentMark {
    id: u64,
}

impl FragmentMark {
    pub(super) fn new(id: u64) -> Self {
        Self { id }
    }
}
