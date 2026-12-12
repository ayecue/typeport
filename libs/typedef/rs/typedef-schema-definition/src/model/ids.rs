/// Dense declaration-order field ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub(crate) u32);

/// Dense declaration-order union variant ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariantId(pub(crate) u32);

/// Dense declaration-order enumeration member ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemberId(pub(crate) u32);

impl FieldId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl VariantId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl MemberId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}
