#[rustfmt::skip]
#[path = "definition.generated.rs"]
mod schema;

pub use schema::*;

pub const CORE: Version = Version { major: 1, minor: 0 };

impl FrameKind {
    pub(crate) const fn byte(self) -> u8 {
        self as u8
    }
}

impl Version {
    pub(crate) fn is_within(self, newer: Self) -> bool {
        self.major == newer.major && self.minor <= newer.minor
    }

    pub(crate) fn select_lower_minor(self, other: Self) -> Self {
        Self {
            major: self.major,
            minor: self.minor.min(other.minor),
        }
    }
}
