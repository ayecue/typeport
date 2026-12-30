/// Whether the source and target store string and list fields as `Cow`. Message fields are `Cow`; struct fields are
/// owned, including those of a flattened struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CowPlacement {
    pub(crate) from: bool,
    pub(crate) to: bool,
}

impl CowPlacement {
    pub(crate) const NONE: Self = Self {
        from: false,
        to: false,
    };

    pub(crate) fn create_uniform(cow_lists: bool) -> Self {
        Self {
            from: cow_lists,
            to: cow_lists,
        }
    }
}
