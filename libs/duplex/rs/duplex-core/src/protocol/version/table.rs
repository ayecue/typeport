use super::{VersionInfo, VersionStatus};
use crate::definition::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionTable {
    pub version: Version,
    pub versions: &'static [VersionInfo],
}

impl VersionTable {
    pub fn find_fingerprint(&self, minor: u16) -> Option<u32> {
        self.versions
            .get(usize::from(minor))
            .map(|version| version.fingerprint)
    }

    pub fn find_status(&self, minor: u16) -> VersionStatus {
        self.versions
            .get(usize::from(minor))
            .map_or(VersionStatus::Current, |version| version.status)
    }
}

#[cfg(test)]
#[path = "tests/table.rs"]
mod tests;
