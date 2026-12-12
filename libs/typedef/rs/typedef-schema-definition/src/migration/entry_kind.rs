/// 0 to 15 are typedef's kinds, 16 and above those of languages built on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryKind(pub u8);

impl EntryKind {
    pub const CONSTANT: Self = Self(6);
    pub const ENUMERATION: Self = Self(2);
    pub const EXTENSION: Self = Self(16);
    pub const FIELD: Self = Self(3);
    pub const IMPORT: Self = Self(7);
    pub const MEMBER: Self = Self(5);
    pub const STRUCT: Self = Self(0);
    pub const TAG_DECLARATION: Self = Self(8);
    pub const TAG_VALUE: Self = Self(9);
    pub const UNION: Self = Self(1);
    pub const VARIANT: Self = Self(4);

    #[must_use]
    pub fn is_extension(self) -> bool {
        self >= Self::EXTENSION
    }
}
