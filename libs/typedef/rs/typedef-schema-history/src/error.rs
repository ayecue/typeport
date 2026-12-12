use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("{file}: {source}")]
    Read {
        file: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{file}: {source}")]
    Write {
        file: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{file}: {reason}")]
    File { file: PathBuf, reason: String },
    #[error("the entry `{path}` is invalid: {reason}")]
    Entry { path: String, reason: String },
    #[error("{folder}: {reason}")]
    Folder { folder: PathBuf, reason: String },
}

impl HistoryError {
    pub fn reject_entry(path: &str, reason: impl Into<String>) -> Self {
        Self::Entry {
            path: path.to_owned(),
            reason: reason.into(),
        }
    }
}
