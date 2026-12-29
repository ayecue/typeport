use super::Version;

pub const CORE: Version = Version { major: 2, minor: 0 };

impl Version {
    pub fn is_within(self, newer: Self) -> bool {
        self.major == newer.major && self.minor <= newer.minor
    }

    #[must_use]
    pub fn select_lower_minor(self, other: Self) -> Self {
        Self {
            major: self.major,
            minor: self.minor.min(other.minor),
        }
    }
}

#[cfg(test)]
#[path = "tests/version.rs"]
mod tests;
