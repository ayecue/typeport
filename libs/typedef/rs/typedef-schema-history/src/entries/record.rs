use std::fmt::Write as _;

use typedef_schema_definition::{Version, VersionMigration};

use super::Entry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryForm {
    /// Every item of the major.
    Model,
    /// The items the minor adds, and the imports it pins at a newer minor.
    Patch,
}

impl HistoryForm {
    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Patch => "patch",
        }
    }

    #[must_use]
    pub fn from_version(version: Version) -> Self {
        if version.minor == 0 {
            Self::Model
        } else {
            Self::Patch
        }
    }
}

/// The hash of the entries, chained after the hash of the previous version of the major.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionLock {
    pub hash: u32,
}

/// The binary encoding revision assigned to newly created major versions.
pub const CURRENT_ENCODING_REVISION: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct VersionRecord {
    pub version: Version,
    pub lock: Option<VersionLock>,
    pub entries: Vec<Entry>,
    /// Of a major's first version: how the previous major's values convert.
    pub migration: Option<VersionMigration>,
    /// Binary encoding revision; revision 1 is the current binary layout.
    pub encoding_revision: u32,
}

impl VersionRecord {
    #[must_use]
    pub fn new(version: Version, entries: Vec<Entry>, migration: Option<VersionMigration>) -> Self {
        Self {
            version,
            lock: None,
            entries,
            migration,
            encoding_revision: CURRENT_ENCODING_REVISION,
        }
    }

    #[must_use]
    pub fn form(&self) -> HistoryForm {
        HistoryForm::from_version(self.version)
    }

    /// One entry per line.
    #[must_use]
    pub fn format_entries(&self) -> String {
        let mut text = String::new();

        for entry in &self.entries {
            let _ = writeln!(text, "{}", entry.to_json());
        }

        text
    }

    pub fn lock(&mut self, previous: Option<u32>) {
        self.lock = Some(VersionLock {
            hash: self.compute_hash(previous),
        });
    }

    pub(crate) fn verify_hash(&self, previous: Option<u32>, lock_hash: u32) -> bool {
        self.compute_hash(previous) == lock_hash
    }
}
