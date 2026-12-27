use std::fmt::Display;
use std::path::{Path, PathBuf};

use crate::files::Repository;

pub struct OutputFolder(typedef_test_support::OutputFolder);

impl OutputFolder {
    #[must_use]
    pub fn create_typescript(folder: impl Into<PathBuf>, package: &'static str) -> Self {
        Self(typedef_test_support::OutputFolder::create_typescript(
            folder, package,
        ))
    }

    #[must_use]
    pub fn create_typescript_package(package: &'static str, folder: &str) -> Self {
        Self::create_typescript(
            Repository::resolve_duplex_ts().join(package).join(folder),
            "duplex-ts",
        )
    }

    #[must_use]
    pub fn create_csharp(folder: impl Into<PathBuf>, package: &'static str) -> Self {
        Self(typedef_test_support::OutputFolder::create_csharp(
            folder, package,
        ))
    }

    /// `folder` is relative to `libs/duplex/rs/<package>`.
    #[must_use]
    pub fn create_rust(package: &'static str, folder: &str) -> Self {
        Self(typedef_test_support::OutputFolder::create_rust(
            Repository::resolve_duplex()
                .join("rs")
                .join(package)
                .join(folder),
            package,
        ))
    }

    #[must_use]
    pub fn create_rust_fixtures() -> Self {
        Self(typedef_test_support::OutputFolder::create_rust(
            Repository::resolve_duplex().join("rs/duplex-test-support/src/fixtures"),
            "duplex-channel",
        ))
    }

    pub fn assert_up_to_date(&self, file: impl AsRef<Path>, text: impl Display) {
        self.0.assert_up_to_date(file, text);
    }

    #[cfg(test)]
    fn verify(&self, path: &Path, text: &str) {
        self.0.verify(path, text);
    }
}

#[cfg(test)]
#[path = "tests/output.rs"]
mod tests;
