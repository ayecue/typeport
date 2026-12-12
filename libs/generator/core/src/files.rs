use std::path::{Path, PathBuf};

use crate::GenerationError;

/// Definition generators return paths relative to the output folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputFile {
    pub path: PathBuf,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Current,
    Stale,
    Missing,
}

impl OutputFile {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
        }
    }

    #[must_use]
    pub fn with_folder(mut self, folder: &Path) -> Self {
        self.path = folder.join(&self.path);

        self
    }

    /// Generated text uses LF; a checkout that converted it to CRLF is current as well.
    #[must_use]
    pub fn compare(&self) -> FileState {
        match std::fs::read_to_string(&self.path) {
            Ok(text) if text.replace("\r\n", "\n") == self.text => FileState::Current,
            Ok(_) => FileState::Stale,
            Err(_) => FileState::Missing,
        }
    }

    pub fn write(&self) -> Result<bool, GenerationError> {
        if self.compare() == FileState::Current {
            return Ok(false);
        }

        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder).map_err(|source| GenerationError::Io {
                path: folder.to_owned(),
                source,
            })?;
        }

        std::fs::write(&self.path, &self.text).map_err(|source| GenerationError::Io {
            path: self.path.clone(),
            source,
        })?;

        Ok(true)
    }

    #[must_use]
    pub fn display_path(&self, base: &Path) -> String {
        self.path
            .strip_prefix(base)
            .unwrap_or(&self.path)
            .display()
            .to_string()
    }
}
