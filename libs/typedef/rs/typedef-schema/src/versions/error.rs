use std::path::PathBuf;

use path_slash::PathExt as _;

use super::Version;
use crate::error::DefinitionError;

#[derive(Debug, thiserror::Error)]
pub enum FolderFailure {
    #[error("has no versions of `{name}`")]
    NoVersions { name: String },
    #[error("has version {version} where {next} is expected next")]
    VersionOrder { version: Version, next: Version },
}

#[derive(Debug, thiserror::Error)]
pub enum VersionHistoryError {
    #[error("{}: {failure}", folder.to_slash_lossy())]
    Folder {
        folder: PathBuf,
        #[source]
        failure: FolderFailure,
    },
    #[error("{}:{error}", file.to_slash_lossy())]
    File {
        file: PathBuf,
        error: DefinitionError,
    },
    #[error("{name} {version}: {reason}")]
    Migration {
        name: String,
        version: Version,
        reason: String,
    },
}
